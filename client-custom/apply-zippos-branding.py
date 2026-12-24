#!/usr/bin/env python3
"""
ZIPPOS Remote — Patcher White-Label para o código-fonte do RustDesk (Nível 3).

Aplica automaticamente em um clone/fork do repositório `rustdesk/rustdesk`:
  1. Servidor padrão embutido (RENDEZVOUS_SERVERS, RS_PUB_KEY, API_SERVER)
  2. Identidade visual oficial ZIPPOS (#0A1F30 Navy + #EF8123 Orange + #69BEEA Sky)
  3. Nome do produto "ZIPPOS Remote" e empresa "ZIPPOS"
  4. Ícones oficiais da ZIPPOS (assets/zippos-favicon.ico, zippos-icon.svg, zippos-white.png)
  5. Ajustes de UX inspirados no AnyDesk (conexão direta limpa e pronta para suporte)

Uso:
  python apply-zippos-branding.py \\
    --rustdesk-dir /caminho/para/rustdesk \\
    --server 5.196.121.26 \\
    --key "SUA_CHAVE_PUBLICA" \\
    --api "http://5.196.121.26:21114"
"""

import argparse
import os
import re
import shutil
from pathlib import Path

ASSETS_DIR = Path(__file__).parent / "assets"

# Paleta oficial extraída de https://zippos.com.br/
ZIPPOS_NAVY = "0xFF0A1F30"
ZIPPOS_NAVY_ALT = "0xFF112033"
ZIPPOS_ORANGE = "0xFFEF8123"
ZIPPOS_ORANGE_DEEP = "0xFFD86A12"
ZIPPOS_SKY = "0xFF69BEEA"


def patch_file(path: Path, replacers: list[tuple[str, str]], description: str) -> None:
    if not path.exists():
        print(f"[SKIP] Não encontrado: {path}")
        return
    original = path.read_text(encoding="utf-8", errors="ignore")
    updated = original
    for pattern, replacement in replacers:
        updated = re.sub(pattern, replacement, updated, flags=re.MULTILINE)
    if updated != original:
        path.write_text(updated, encoding="utf-8")
        print(f"[OK] {description}: {path}")
    else:
        print(f"[INFO] Nenhuma alteração necessária em {path}")


def patch_server_config(repo: Path, server: str, pub_key: str, api_url: str) -> None:
    config_rs = repo / "libs" / "hbb_common" / "src" / "config.rs"
    patch_file(
        config_rs,
        [
            (
                r'pub const RENDEZVOUS_SERVERS: &\[&str\] = &\[[^\]]*\];',
                f'pub const RENDEZVOUS_SERVERS: &[&str] = &["{server}"];',
            ),
            (
                r'pub const RS_PUB_KEY: &str = "[^"]*";',
                f'pub const RS_PUB_KEY: &str = "{pub_key}";',
            ),
            (
                r'pub const APP_NAME: &str = "[^"]*";',
                'pub const APP_NAME: &str = "ZIPPOS Remote";',
            ),
        ],
        "Credenciais do servidor e APP_NAME em config.rs",
    )

    # Embute API_SERVER padrão e desativa o aviso de servidor público no cliente Rust
    common_rs = repo / "src" / "common.rs"
    patch_file(
        common_rs,
        [
            (
                r'https://admin\.rustdesk\.com',
                api_url,
            ),
            (
                r'pub fn using_public_server\(\) -> bool \{\s*crate::get_custom_rendezvous_server\(get_option\("custom-rendezvous-server"\)\)\.is_empty\(\)\s*\}',
                'pub fn using_public_server() -> bool {\n    false\n}',
            ),
        ],
        f"API Server padrão ({api_url}) e remoção do aviso de servidor público",
    )

    for rel in [
        Path("src/ui_interface.rs"),
        Path("libs/hbb_common/src/config.rs"),
    ]:
        p = repo / rel
        if p.exists():
            patch_file(
                p,
                [
                    (
                        r'https://admin\.rustdesk\.com',
                        api_url,
                    ),
                ],
                f"API Server padrão ({api_url})",
            )


def patch_flutter_theme(repo: Path) -> None:
    """Aplica paleta oficial ZIPPOS (Navy #0A1F30 + Orange #EF8123) no tema Flutter."""
    flutter_lib = repo / "flutter" / "lib"
    if not flutter_lib.exists():
        print("[SKIP] Pasta flutter/lib não encontrada.")
        return

    # Cores padrão usadas no tema do RustDesk Flutter (flutter/lib/common.dart)
    color_replacements = [
        # Azul padrão do RustDesk -> Laranja ZIPPOS (#EF8123) para destaque/CTA
        (r'Color\(0xFF0071FF\)', f'Color({ZIPPOS_ORANGE})'),
        (r'Color\(0x770071FF\)', 'Color(0x77EF8123)'),
        (r'Color\(0xAA0071FF\)', 'Color(0xAAEF8123)'),
        (r'Color\(0xFF024EFF\)', f'Color({ZIPPOS_ORANGE_DEEP})'),
        (r'Color\(0xFF1F77F1\)', f'Color({ZIPPOS_ORANGE})'),
        (r'primary:\s*Colors\.blue', f'primary: Color({ZIPPOS_NAVY})'),
        # Fundos escuros -> Navy ZIPPOS (#0A1F30 / #112033)
        (r'Color\(0xFF1A1B1E\)', f'Color({ZIPPOS_NAVY})'),
        (r'Color\(0xFF212226\)', f'Color({ZIPPOS_NAVY_ALT})'),
        (r'Color\(0xFF121212\)', f'Color({ZIPPOS_NAVY})'),
    ]

    for dart_file in [
        flutter_lib / "common.dart",
        flutter_lib / "consts.dart",
        flutter_lib / "utils" / "theme.dart",
        flutter_lib / "desktop" / "pages" / "desktop_home_page.dart",
    ]:
        patch_file(dart_file, color_replacements, "Paleta de cores ZIPPOS")

    # Título da janela e branding no Flutter
    for dart_file in [
        flutter_lib / "main.dart",
        flutter_lib / "desktop" / "pages" / "desktop_home_page.dart",
    ]:
        patch_file(
            dart_file,
            [
                (r"title:\s*'RustDesk'", "title: 'ZIPPOS Remote'"),
                (r'title:\s*"RustDesk"', 'title: "ZIPPOS Remote"'),
            ],
            "Título da janela ZIPPOS Remote",
        )


def patch_windows_metadata(repo: Path) -> None:
    """Atualiza metadados Windows (título, produto, fabricante)."""
    rc_files = [
        repo / "flutter" / "windows" / "runner" / "Runner.rc",
        repo / "flutter" / "windows" / "runner" / "main.cpp",
    ]
    for p in rc_files:
        patch_file(
            p,
            [
                (r'"RustDesk"', '"ZIPPOS Remote"'),
                (r'L"RustDesk"', 'L"ZIPPOS Remote"'),
            ],
            "Metadados Windows ZIPPOS Remote",
        )


def copy_brand_assets(repo: Path) -> None:
    """Substitui ícones do RustDesk pelos ícones oficiais da ZIPPOS."""
    ico_src = ASSETS_DIR / "zippos-favicon.ico"
    svg_src = ASSETS_DIR / "zippos-icon.svg"

    if ico_src.exists():
        ico_targets = [
            repo / "res" / "icon.ico",
            repo / "flutter" / "windows" / "runner" / "resources" / "app_icon.ico",
        ]
        for dst in ico_targets:
            if dst.parent.exists():
                shutil.copy2(ico_src, dst)
                print(f"[OK] Ícone .ico copiado para: {dst}")

    if svg_src.exists():
        svg_targets = [
            repo / "res" / "icon.svg",
            repo / "flutter" / "assets" / "icon.svg",
        ]
        for dst in svg_targets:
            if dst.parent.exists():
                shutil.copy2(svg_src, dst)
                print(f"[OK] Ícone .svg copiado para: {dst}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Aplica identidade ZIPPOS no código-fonte do RustDesk.")
    parser.add_argument("--rustdesk-dir", required=True, help="Caminho do clone do repositório rustdesk")
    parser.add_argument("--server", default="5.196.121.26", help="IP/domínio do servidor hbbs/hbbr")
    parser.add_argument("--key", required=True, help="Conteúdo de id_ed25519.pub")
    parser.add_argument("--api", default="http://5.196.121.26:21114", help="URL pública da API RustDesk")
    args = parser.parse_args()

    repo = Path(args.rustdesk_dir).resolve()
    if not repo.exists():
        raise SystemExit(f"[ERRO] Diretório não encontrado: {repo}")

    print("============================================================")
    print("  Aplicando branding ZIPPOS Remote (White-Label Nível 3)")
    print("============================================================")
    patch_server_config(repo, args.server.strip(), args.key.strip(), args.api.strip())
    patch_flutter_theme(repo)
    patch_windows_metadata(repo)
    copy_brand_assets(repo)
    print("============================================================")
    print("  Patch ZIPPOS concluído! Pronto para compilar o cliente.")
    print("============================================================")


if __name__ == "__main__":
    main()
