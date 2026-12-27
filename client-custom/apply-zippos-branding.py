#!/usr/bin/env python3
"""
ZIPPOS Remote — Patcher White-Label Completo para RustDesk 1.5.5 (Nível 3).

Suporta dois perfis (`--mode`):
  - `tech`   : ZIPPOS Remote Técnico (interface completa + painel/address book)
  - `client` : ZIPPOS Suporte Cliente (modo QuickSupport estilo AnyDesk:
               somente recebimento / incoming-only, sem configurações de rede,
               janela compacta focada em Logo ZIPPOS + ID + Senha + Copiar WhatsApp)

Personalizações aplicadas em ambos os perfis:
  1. Servidor padrão embutido (RENDEZVOUS_SERVERS, RS_PUB_KEY, API_SERVER) e remoção
     do aviso de servidor público (`using_public_server() -> false`)
  2. Tema escuro Navy oficial ZIPPOS (#0A1F30 / #112033) como padrão de fábrica,
     botões Laranja (#EF8123) e detalhes Sky (#69BEEA)
  3. Logo oficial ZIPPOS (`zippos-white.png`) + cabeçalho "Suporte Técnico ZIPPOS"
     na barra lateral
  4. Botão 1-clique "Copiar ID + Senha" formatado para colar direto no WhatsApp
  5. Links e referências externas redirecionados para https://zippos.com.br
  6. Ícones oficiais ZIPPOS (.ico / .svg / .png)
"""

import argparse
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


def patch_file(path: Path, replacers: list[tuple[str, str]], description: str) -> bool:
    if not path.exists():
        print(f"[SKIP] Não encontrado: {path}")
        return False
    original = path.read_text(encoding="utf-8", errors="ignore")
    updated = original
    for pattern, replacement in replacers:
        updated = re.sub(pattern, replacement, updated, flags=re.MULTILINE)
    if updated != original:
        path.write_text(updated, encoding="utf-8")
        print(f"[OK] {description}: {path}")
        return True
    print(f"[INFO] Nenhuma alteração necessária em {path}")
    return False


def patch_server_config(repo: Path, server: str, pub_key: str, api_url: str, app_name: str) -> None:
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
                f'pub const APP_NAME: &str = "{app_name}";',
            ),
        ],
        f"Credenciais do servidor e APP_NAME ({app_name}) em config.rs",
    )

    common_rs = repo / "src" / "common.rs"
    patch_file(
        common_rs,
        [
            (r'https://admin\.rustdesk\.com', api_url),
            (
                r'pub fn using_public_server\(\) -> bool \{\s*crate::get_custom_rendezvous_server\(get_option\("custom-rendezvous-server"\)\)\.is_empty\(\)\s*\}',
                'pub fn using_public_server() -> bool {\n    false\n}',
            ),
        ],
        f"API Server padrão ({api_url}) e remoção do aviso de servidor público",
    )

    # Compatibilidade com hbbs open-source + lejianwen/rustdesk-api:
    # Quando o técnico está logado na API open-source (token != ""), o RustDesk 1.5.5
    # tenta handshake Pro-only `secure_tcp` no hbbs (21116), dando timeout de 18s.
    # A criptografia ponta a ponta (E2EE) da sessão remota continua intacta.
    client_rs = repo / "src" / "client.rs"
    patch_file(
        client_rs,
        [
            (
                r'let legacy_secure = !key\.is_empty\(\) && \(!token\.is_empty\(\) \|\| !switch_code\.is_empty\(\)\);',
                'let legacy_secure = false;',
            ),
        ],
        "Compatibilidade login API open-source + hbbs (evita Failed to secure tcp)",
    )


def patch_client_only_mode(repo: Path) -> None:
    """Ativa modo QuickSupport (incoming-only + sem configurações/conta) para o executável Cliente."""
    flutter_ffi = repo / "src" / "flutter_ffi.rs"
    patch_file(
        flutter_ffi,
        [
            (
                r'pub fn is_incoming_only\(\) -> SyncReturn<bool> \{\s*SyncReturn\(config::is_incoming_only\(\)\)\s*\}',
                'pub fn is_incoming_only() -> SyncReturn<bool> {\n    SyncReturn(true)\n}',
            ),
            (
                r'pub fn is_disable_settings\(\) -> SyncReturn<bool> \{\s*SyncReturn\(config::is_disable_settings\(\)\)\s*\}',
                'pub fn is_disable_settings() -> SyncReturn<bool> {\n    SyncReturn(true)\n}',
            ),
            (
                r'pub fn is_disable_ab\(\) -> SyncReturn<bool> \{\s*SyncReturn\(config::is_disable_ab\(\)\)\s*\}',
                'pub fn is_disable_ab() -> SyncReturn<bool> {\n    SyncReturn(true)\n}',
            ),
            (
                r'pub fn is_disable_account\(\) -> SyncReturn<bool> \{\s*SyncReturn\(config::is_disable_account\(\)\)\s*\}',
                'pub fn is_disable_account() -> SyncReturn<bool> {\n    SyncReturn(true)\n}',
            ),
        ],
        "Modo Cliente Só Suporte (incoming-only + bloqueio de configurações) em flutter_ffi.rs",
    )

    ui_rs = repo / "src" / "ui.rs"
    patch_file(
        ui_rs,
        [
            (
                r'fn is_incoming_only\(&self\) -> bool \{\s*hbb_common::config::is_incoming_only\(\)\s*\}',
                'fn is_incoming_only(&self) -> bool {\n        true\n    }',
            ),
            (
                r'pub fn is_disable_settings\(&self\) -> bool \{\s*hbb_common::config::is_disable_settings\(\)\s*\}',
                'pub fn is_disable_settings(&self) -> bool {\n        true\n    }',
            ),
            (
                r'pub fn is_disable_account\(&self\) -> bool \{\s*hbb_common::config::is_disable_account\(\)\s*\}',
                'pub fn is_disable_account(&self) -> bool {\n        true\n    }',
            ),
            (
                r'pub fn is_disable_ab\(&self\) -> bool \{\s*hbb_common::config::is_disable_ab\(\)\s*\}',
                'pub fn is_disable_ab(&self) -> bool {\n        true\n    }',
            ),
        ],
        "Modo Cliente Só Suporte em ui.rs",
    )


def patch_flutter_theme_and_links(repo: Path, app_name: str) -> None:
    """Aplica paleta ZIPPOS, tema escuro Navy como padrão e links zippos.com.br."""
    flutter_lib = repo / "flutter" / "lib"
    common_dart = flutter_lib / "common.dart"

    patch_file(
        common_dart,
        [
            # Laranja ZIPPOS para botões e acentos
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
            (r'Color\(0xFF1D1D1D\)', f'Color({ZIPPOS_NAVY})'),
            (r'Color\(0xFF2B2B2B\)', f'Color({ZIPPOS_NAVY_ALT})'),
            # Tema escuro Navy como padrão na primeira abertura
            (
                r'default:\s*\n\s*return ThemeMode\.system;',
                'default:\n        return ThemeMode.dark;',
            ),
            # Links RustDesk -> ZIPPOS
            (r'https://rustdesk\.com/pricing', 'https://zippos.com.br'),
            (r'https://rustdesk\.com/download', 'https://zippos.com.br'),
            (r"Uri\.parse\('https://rustdesk\.com'\)", "Uri.parse('https://zippos.com.br')"),
        ],
        "Tema escuro Navy padrão, paleta ZIPPOS e links em common.dart",
    )

    conn_page = flutter_lib / "desktop" / "pages" / "connection_page.dart"
    patch_file(
        conn_page,
        [
            (r'https://rustdesk\.com/pricing', 'https://zippos.com.br'),
            (r'https://rustdesk\.com', 'https://zippos.com.br'),
        ],
        "Links ZIPPOS em connection_page.dart",
    )

    main_dart = flutter_lib / "main.dart"
    patch_file(
        main_dart,
        [
            (r"title:\s*'RustDesk'", f"title: '{app_name}'"),
            (r'title:\s*"RustDesk"', f'title: "{app_name}"'),
        ],
        f"Título {app_name} em main.dart",
    )


def patch_home_page_zippos_ui(repo: Path, mode: str) -> None:
    """Injeta Logo oficial ZIPPOS + subtítulo + botão 'Copiar ID + Senha' na barra lateral."""
    home_dart = repo / "flutter" / "lib" / "desktop" / "pages" / "desktop_home_page.dart"
    if not home_dart.exists():
        print(f"[SKIP] Não encontrado: {home_dart}")
        return

    subtitle = "Suporte Técnico ZIPPOS" if mode == "client" else "ZIPPOS Remote · Técnico"

    zippos_header_widget = f"""Container(
        width: double.infinity,
        margin: const EdgeInsets.fromLTRB(14, 14, 14, 4),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 12),
        decoration: BoxDecoration(
          color: const Color({ZIPPOS_NAVY}),
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: const Color({ZIPPOS_ORANGE}).withOpacity(0.55), width: 1),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Image.asset(
              'assets/zippos-white.png',
              height: 28,
              fit: BoxFit.contain,
            ),
            const SizedBox(height: 6),
            Text(
              '{subtitle}',
              style: const TextStyle(
                color: Color({ZIPPOS_SKY}),
                fontSize: 11,
                fontWeight: FontWeight.w600,
                letterSpacing: 0.4,
              ),
              textAlign: TextAlign.center,
            ),
          ],
        ),
      )"""

    copy_whatsapp_widget = f"""if (!isOutgoingOnly)
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
          child: SizedBox(
            width: double.infinity,
            height: 36,
            child: ElevatedButton.icon(
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color({ZIPPOS_ORANGE}),
                foregroundColor: Colors.white,
                elevation: 0,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(6),
                ),
              ),
              icon: const Icon(Icons.copy, size: 15),
              label: const Text(
                'Copiar ID + Senha',
                style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
              ),
              onPressed: () {{
                final id = gFFI.serverModel.serverId.text.trim();
                final pwd = gFFI.serverModel.serverPasswd.text.trim();
                final msg = 'ZIPPOS Suporte\\nID: $id\\nSenha: $pwd';
                Clipboard.setData(ClipboardData(text: msg));
                showToast('ID e senha copiados para o WhatsApp!');
              }},
            ),
          ),
        ),"""

    original = home_dart.read_text(encoding="utf-8", errors="ignore")
    updated = original

    # 1. Substitui loadLogo() pelo cabeçalho oficial ZIPPOS
    logo_target = "      Align(\n        alignment: Alignment.center,\n        child: loadLogo(),\n      ),"
    if logo_target in updated:
        updated = updated.replace(logo_target, f"      {zippos_header_widget},", 1)
    else:
        print("[AVISO] Bloco loadLogo() não encontrado exatamente em desktop_home_page.dart")

    # 2. Adiciona botão "Copiar ID + Senha" logo abaixo do buildPasswordBoard(context)
    studio_btn_widget = ""
    if mode == "tech":
        studio_btn_widget = f"""
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 6, 16, 4),
        child: SizedBox(
          width: double.infinity,
          height: 34,
          child: OutlinedButton.icon(
            style: OutlinedButton.styleFrom(
              backgroundColor: const Color({ZIPPOS_NAVY}),
              foregroundColor: const Color({ZIPPOS_SKY}),
              side: const BorderSide(color: Color({ZIPPOS_SKY}), width: 1),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(6),
              ),
            ),
            icon: const Icon(Icons.movie_creation_outlined, size: 16),
            label: const Text(
              'ZIPPOS Video Studio',
              style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
            ),
            onPressed: () {{
              if (!launchZipposStudio([])) {{
                showToast('ZIPPOS Video Studio não encontrado nesta máquina.');
              }}
            }},
          ),
        ),
      ),"""

    pwd_target = "      if (!isOutgoingOnly) buildPasswordBoard(context),"
    if pwd_target in updated:
        updated = updated.replace(pwd_target, f"{pwd_target}\n      {copy_whatsapp_widget}{studio_btn_widget}", 1)
    else:
        print("[AVISO] Bloco buildPasswordBoard() não encontrado exatamente em desktop_home_page.dart")

    # 3. Substitui links rustdesk.com -> zippos.com.br
    updated = updated.replace("https://rustdesk.com/download", "https://zippos.com.br")

    if updated != original:
        home_dart.write_text(updated, encoding="utf-8")
        print(f"[OK] Cabeçalho ZIPPOS + botão Copiar ID/Senha injetados ({mode}): {home_dart}")
    else:
        print(f"[INFO] Nenhuma alteração aplicada em {home_dart}")


def patch_zippos_studio_integration(repo: Path) -> None:
    """
    Fase 2 (apenas modo Técnico):
      1. Injeta helper `launchZipposStudio(args)` em flutter/lib/common.dart
      2. Substitui o botão nativo de gravar sessão em remote_toolbar.dart pelo gravador
         do ZIPPOS Video Studio (grava tela + voz local sem nunca vazar para o cliente).
    """
    common_dart = repo / "flutter" / "lib" / "common.dart"
    if common_dart.exists():
        txt = common_dart.read_text(encoding="utf-8", errors="ignore")
        if "launchZipposStudio(" not in txt:
            if "import 'dart:io' as dio;" not in txt:
                txt = "import 'dart:io' as dio;\n" + txt
            helper = """

/// Localiza e aciona o ZIPPOS Video Studio nativo (gravação local com voz sem vazar no remoto).
bool launchZipposStudio(List<String> args) {
  try {
    final exeDir = dio.File(dio.Platform.resolvedExecutable).parent.path;
    final localApp = dio.Platform.environment['LOCALAPPDATA'] ?? '';
    final progFiles = dio.Platform.environment['ProgramFiles'] ?? 'C:\\\\Program Files';
    final candidates = <String>[
      '$exeDir\\\\Studio\\\\ZIPPOS-Studio.exe',
      '$exeDir\\\\ZIPPOS-Studio.exe',
      '$progFiles\\\\ZIPPOS\\\\Studio\\\\ZIPPOS-Studio.exe',
      '$progFiles\\\\ZIPPOS\\\\ZIPPOS-Studio.exe',
      if (localApp.isNotEmpty) '$localApp\\\\ZIPPOS\\\\Studio\\\\ZIPPOS-Studio.exe',
    ];
    for (final c in candidates) {
      if (dio.File(c).existsSync()) {
        dio.Process.start(c, args, mode: dio.ProcessStartMode.detached);
        return true;
      }
    }
  } catch (_) {}
  return false;
}
"""
            txt = txt + helper
            common_dart.write_text(txt, encoding="utf-8")
            print(f"[OK] Helper launchZipposStudio() injetado em {common_dart}")

    toolbar_dart = repo / "flutter" / "lib" / "desktop" / "widgets" / "remote_toolbar.dart"
    if toolbar_dart.exists():
        txt = toolbar_dart.read_text(encoding="utf-8", errors="ignore")
        orig = txt
        txt = txt.replace(
            "      onPressed: () => recordingModel.toggle(),",
            "      onPressed: () {\n"
            "        if (!launchZipposStudio(['--toggle-record'])) {\n"
            "          showToast('ZIPPOS Video Studio não encontrado. Instale o pacote completo do técnico.');\n"
            "        }\n"
            "      },",
            1,
        )
        txt = txt.replace(
            "      tooltip: recordingModel.start\n"
            "          ? 'Stop session recording'\n"
            "          : 'Start session recording',",
            "      tooltip: 'Gravar Tela + Voz (ZIPPOS Studio · F9)',",
            1,
        )
        if txt != orig:
            toolbar_dart.write_text(txt, encoding="utf-8")
            print(f"[OK] Botão Gravar da sessão remota trocado pelo ZIPPOS Studio em {toolbar_dart}")
        else:
            print(f"[AVISO] Trecho _RecordMenu não encontrado exatamente em {toolbar_dart}")


def patch_windows_metadata(repo: Path, app_name: str) -> None:
    rc_files = [
        repo / "flutter" / "windows" / "runner" / "Runner.rc",
        repo / "flutter" / "windows" / "runner" / "main.cpp",
    ]
    for p in rc_files:
        patch_file(
            p,
            [
                (r'"RustDesk"', f'"{app_name}"'),
                (r'L"RustDesk"', f'L"{app_name}"'),
            ],
            f"Metadados Windows ({app_name})",
        )


def copy_brand_assets(repo: Path) -> None:
    ico_src = ASSETS_DIR / "zippos-favicon.ico"
    svg_src = ASSETS_DIR / "zippos-icon.svg"
    png_src = ASSETS_DIR / "zippos-white.png"

    if ico_src.exists():
        for dst in [
            repo / "res" / "icon.ico",
            repo / "flutter" / "windows" / "runner" / "resources" / "app_icon.ico",
        ]:
            if dst.parent.exists():
                shutil.copy2(ico_src, dst)
                print(f"[OK] Ícone .ico copiado para: {dst}")

    if svg_src.exists():
        for dst in [
            repo / "res" / "icon.svg",
            repo / "flutter" / "assets" / "icon.svg",
        ]:
            if dst.parent.exists():
                shutil.copy2(svg_src, dst)
                print(f"[OK] Ícone .svg copiado para: {dst}")

    if png_src.exists():
        dst = repo / "flutter" / "assets" / "zippos-white.png"
        if dst.parent.exists():
            shutil.copy2(png_src, dst)
            print(f"[OK] Logo branca ZIPPOS copiada para: {dst}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Aplica identidade ZIPPOS no código-fonte do RustDesk.")
    parser.add_argument("--rustdesk-dir", required=True, help="Caminho do clone do repositório rustdesk")
    parser.add_argument("--server", default="5.196.121.26", help="IP/domínio do servidor hbbs/hbbr")
    parser.add_argument("--key", required=True, help="Conteúdo de id_ed25519.pub")
    parser.add_argument("--api", default="http://5.196.121.26:21114", help="URL pública da API RustDesk")
    parser.add_argument(
        "--mode",
        choices=["tech", "client"],
        default="tech",
        help="tech = ZIPPOS Remote Técnico (completo); client = ZIPPOS Suporte Cliente (só entrada)",
    )
    args = parser.parse_args()

    repo = Path(args.rustdesk_dir).resolve()
    if not repo.exists():
        raise SystemExit(f"[ERRO] Diretório não encontrado: {repo}")

    app_name = "ZIPPOS Suporte" if args.mode == "client" else "ZIPPOS Remote"

    print("============================================================")
    print(f"  Aplicando branding {app_name} (mode={args.mode})")
    print("============================================================")
    patch_server_config(repo, args.server.strip(), args.key.strip(), args.api.strip(), app_name)
    if args.mode == "client":
        patch_client_only_mode(repo)
    patch_flutter_theme_and_links(repo, app_name)
    patch_home_page_zippos_ui(repo, args.mode)
    if args.mode == "tech":
        patch_zippos_studio_integration(repo)
    patch_windows_metadata(repo, app_name)
    copy_brand_assets(repo)
    print("============================================================")
    print(f"  Patch {app_name} concluído com sucesso!")
    print("============================================================")


if __name__ == "__main__":
    main()
