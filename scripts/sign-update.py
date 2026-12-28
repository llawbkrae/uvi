#!/usr/bin/env python3
"""Ký và xác minh manifest cập nhật của uvi bằng Ed25519.

Công cụ dòng lệnh phụ trợ cho release:
- generate-key: tạo khóa riêng Ed25519 PKCS8 PEM mới, in khóa công khai dạng hex.
- sign: ký đúng các byte của manifest, ghi <manifest>.sig dạng hex thường kèm newline.
- public-key: in khóa công khai dạng hex từ tệp khóa riêng.
- verify: kiểm tra chữ ký <manifest>.sig bằng khóa công khai dạng hex.

Phụ thuộc duy nhất ngoài thư viện chuẩn là cryptography. Không bao giờ in nội dung khóa riêng.
"""
from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ed25519

HEX_PUBLIC_KEY = re.compile(r"^[0-9a-fA-F]{64}$")
HEX_SIGNATURE = re.compile(r"^[0-9a-fA-F]{128}$")


class CliError(Exception):
    """Lỗi nghiệp vụ với thông báo tiếng Việt dành cho người dùng."""


def parse_private_key_pem(pem: bytes, source: str) -> ed25519.Ed25519PrivateKey:
    """Đọc khóa riêng Ed25519 từ PEM PKCS8 không mật khẩu; không đưa nội dung khóa vào lỗi."""
    try:
        key = serialization.load_pem_private_key(pem, password=None)
    except Exception:
        raise CliError(
            f"Khóa riêng trong {source} không hợp lệ hoặc không phải Ed25519 PKCS8 PEM không mật khẩu."
        ) from None
    if not isinstance(key, ed25519.Ed25519PrivateKey):
        raise CliError(f"Khóa riêng trong {source} không phải khóa Ed25519.")
    return key


def load_private_key_file(path: Path) -> ed25519.Ed25519PrivateKey:
    """Đọc khóa riêng từ tệp PEM."""
    try:
        pem = path.read_bytes()
    except OSError as exc:
        raise CliError(f"Không đọc được tệp khóa '{path}': {exc.strerror or exc}.") from None
    return parse_private_key_pem(pem, f"tệp '{path}'")


def public_key_hex(key: ed25519.Ed25519PrivateKey) -> str:
    """Trả về khóa công khai Ed25519 dạng hex thường (32 byte, 64 ký tự)."""
    raw = key.public_key().public_bytes(
        encoding=serialization.Encoding.Raw,
        format=serialization.PublicFormat.Raw,
    )
    return raw.hex()


def cmd_generate_key(args: argparse.Namespace) -> None:
    """Tạo khóa riêng mới, từ chối ghi đè tệp đã tồn tại, chỉ in khóa công khai."""
    out = Path(args.out)
    key = ed25519.Ed25519PrivateKey.generate()
    pem = key.private_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PrivateFormat.PKCS8,
        encryption_algorithm=serialization.NoEncryption(),
    )
    try:
        out.parent.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        raise CliError(f"Không tạo được thư mục cha cho '{out}': {exc.strerror or exc}.") from None
    try:
        # O_EXCL bảo đảm không ghi đè, kể cả khi tệp xuất hiện ngay trước lúc mở.
        fd = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError:
        raise CliError(f"Tệp khóa đã tồn tại, từ chối ghi đè: '{out}'.") from None
    except OSError as exc:
        raise CliError(f"Không tạo được tệp khóa '{out}': {exc.strerror or exc}.") from None
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(pem)
    except OSError as exc:
        try:
            out.unlink(missing_ok=True)
        except OSError:
            pass
        raise CliError(f"Không ghi được tệp khóa '{out}': {exc.strerror or exc}.") from None
    print(public_key_hex(key))


def cmd_sign(args: argparse.Namespace) -> None:
    """Ký đúng các byte của manifest và ghi chữ ký hex thường kèm newline vào <manifest>.sig."""
    manifest = Path(args.manifest)
    try:
        data = manifest.read_bytes()
    except OSError as exc:
        raise CliError(f"Không đọc được manifest '{manifest}': {exc.strerror or exc}.") from None

    if args.key_env is not None:
        env_name = args.key_env
        pem_text = os.environ.get(env_name)
        if pem_text is None or not pem_text.strip():
            raise CliError(
                f"Thiếu biến môi trường {env_name} chứa khóa riêng Ed25519; không thể ký manifest."
            )
        key = parse_private_key_pem(pem_text.encode("utf-8"), f"biến môi trường {env_name}")
    else:
        key = load_private_key_file(Path(args.key_file))

    try:
        signature = key.sign(data)
    except Exception:
        raise CliError("Ký manifest thất bại.") from None

    signature_path = Path(str(manifest) + ".sig")
    try:
        signature_path.write_bytes((signature.hex() + "\n").encode("ascii"))
    except OSError as exc:
        raise CliError(
            f"Không ghi được tệp chữ ký '{signature_path}': {exc.strerror or exc}."
        ) from None
    print(f"Đã ký manifest: {manifest} -> {signature_path}")


def cmd_public_key(args: argparse.Namespace) -> None:
    """In khóa công khai dạng hex từ tệp khóa riêng."""
    key = load_private_key_file(Path(args.key_file))
    print(public_key_hex(key))


def cmd_verify(args: argparse.Namespace) -> None:
    """Xác minh <manifest>.sig bằng khóa công khai hex."""
    if not HEX_PUBLIC_KEY.fullmatch(args.public_key_hex):
        raise CliError("Khóa công khai phải là đúng 64 ký tự hex (32 byte Ed25519).")
    manifest = Path(args.manifest)
    signature_path = Path(str(manifest) + ".sig")
    try:
        data = manifest.read_bytes()
    except OSError as exc:
        raise CliError(f"Không đọc được manifest '{manifest}': {exc.strerror or exc}.") from None
    try:
        signature_text = signature_path.read_text(encoding="ascii")
    except (OSError, UnicodeDecodeError) as exc:
        detail = getattr(exc, "strerror", None) or "nội dung không phải ASCII"
        raise CliError(f"Không đọc được tệp chữ ký '{signature_path}': {detail}.") from None
    signature_hex = signature_text.strip()
    if not HEX_SIGNATURE.fullmatch(signature_hex):
        raise CliError(
            f"Tệp chữ ký '{signature_path}' phải là đúng 128 ký tự hex (64 byte Ed25519)."
        )
    try:
        public_key = ed25519.Ed25519PublicKey.from_public_bytes(
            bytes.fromhex(args.public_key_hex)
        )
        public_key.verify(bytes.fromhex(signature_hex), data)
    except InvalidSignature:
        raise CliError(f"Chữ ký không hợp lệ cho manifest '{manifest}'.") from None
    except Exception:
        raise CliError("Không xác minh được chữ ký.") from None
    print(f"Chữ ký hợp lệ: {manifest}")


def build_parser() -> argparse.ArgumentParser:
    """Dựng bộ phân tích tham số dòng lệnh."""
    parser = argparse.ArgumentParser(
        description="Ký và xác minh manifest cập nhật của uvi bằng Ed25519."
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    generate_parser = subparsers.add_parser(
        "generate-key", help="Tạo khóa riêng Ed25519 mới và in khóa công khai dạng hex."
    )
    generate_parser.add_argument(
        "--out", required=True, help="Tệp khóa riêng PKCS8 PEM cần tạo (từ chối ghi đè)."
    )
    generate_parser.set_defaults(handler=cmd_generate_key)

    sign_parser = subparsers.add_parser(
        "sign", help="Ký manifest và ghi chữ ký vào <manifest>.sig."
    )
    sign_parser.add_argument("manifest", help="Đường dẫn tệp manifest JSON cần ký.")
    key_source = sign_parser.add_mutually_exclusive_group(required=True)
    key_source.add_argument(
        "--key-env", metavar="ENV_NAME", help="Tên biến môi trường chứa khóa riêng PEM."
    )
    key_source.add_argument(
        "--key-file", metavar="PATH", help="Tệp khóa riêng PEM (tiện thử cục bộ)."
    )
    sign_parser.set_defaults(handler=cmd_sign)

    public_parser = subparsers.add_parser(
        "public-key", help="In khóa công khai dạng hex từ tệp khóa riêng."
    )
    public_parser.add_argument("--key-file", required=True, help="Tệp khóa riêng PEM.")
    public_parser.set_defaults(handler=cmd_public_key)

    verify_parser = subparsers.add_parser(
        "verify", help="Xác minh <manifest>.sig bằng khóa công khai dạng hex."
    )
    verify_parser.add_argument("manifest", help="Đường dẫn tệp manifest JSON cần xác minh.")
    verify_parser.add_argument(
        "--public-key-hex", required=True, help="Khóa công khai Ed25519 dạng hex (64 ký tự)."
    )
    verify_parser.set_defaults(handler=cmd_verify)

    return parser


def main(argv: list[str] | None = None) -> int:
    """Điểm vào CLI; trả mã thoát 0 khi thành công, 1 khi lỗi nghiệp vụ."""
    # Thông báo tiếng Việt luôn ghi UTF-8, kể cả khi console Windows dùng mã hóa khác.
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure is not None:
            try:
                reconfigure(encoding="utf-8")
            except (OSError, ValueError):
                pass
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        args.handler(args)
    except CliError as exc:
        print(f"Lỗi: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
