# <img src="docs/logo.png" width="40" align="top" /> HashiMemo

**Notas em Markdown, simples e locais.** Um app de desktop em Rust com editor por blocos, grupos, lembretes e cofre com PIN.

[![Licença](https://img.shields.io/badge/licen%C3%A7a-GPL--3.0-blue.svg)](LICENSE)
[![Plataformas](https://img.shields.io/badge/plataformas-Windows%20%7C%20Linux-lightgrey.svg)](#downloads)
[![Versão](https://img.shields.io/badge/vers%C3%A3o-0.2.0-8a5cf5.svg)](https://github.com/weslinsx/hashimemo/releases/latest)

<p align="center">
  <img src="docs/screenshots/notes.png" width="240" alt="Lista de notas" />
  <img src="docs/screenshots/editor.png" width="240" alt="Editor de nota" />
  <img src="docs/screenshots/save-dialog.png" width="240" alt="Diálogo de salvar" />
</p>

## Por que HashiMemo

- **Seus dados, seus arquivos.** Cada nota é um `.md` comum, legível por qualquer editor.
- **Sem nuvem e sem telemetria.** Tudo fica no seu computador.
- **Leve.** Feito em Rust com egui; abre rápido e não depende de navegador.
- **Para quem escreve todo dia.** Grupos, cores, fixar, busca e lembretes.

## Recursos

- Notas em Markdown com títulos, listas, tarefas, citações e código
- Editor por blocos, sem marcadores na tela
- Grupos, cores, notas fixadas e busca
- Imagens coladas direto na nota
- Lembretes com aviso na hora marcada
- Cofre com PIN para notas protegidas
- Bolha de bandeja (Kami) e atalho global no Windows e no Linux
- Tema claro e escuro, fonte de 80% a 200%
- CLI para listar, buscar, ler, criar e editar notas

## Downloads

| Plataforma | Arquivo | Formato |
|---|---|---|
| Windows | [HashiMemo_0.2.0_x64_setup.exe](https://github.com/weslinsx/hashimemo/releases/latest/download/HashiMemo_0.2.0_x64_setup.exe) | Instalador (recomendado) |
| Windows | [HashiMemo_0.2.0_x64.msi](https://github.com/weslinsx/hashimemo/releases/latest/download/HashiMemo_0.2.0_x64.msi) | MSI (instalação padrão) |
| Windows | [HashiMemo_0.2.0_portable_x64.zip](https://github.com/weslinsx/hashimemo/releases/latest/download/HashiMemo_0.2.0_portable_x64.zip) | Portátil (sem instalar) |
| Arch Linux | [hashimemo-0.2.0-1-x86_64.pkg.tar.zst](https://github.com/weslinsx/hashimemo/releases/latest/download/hashimemo-0.2.0-1-x86_64.pkg.tar.zst) | Pacote pacman |
| Linux | [HashiMemo-0.2.0-x86_64.AppImage](https://github.com/weslinsx/hashimemo/releases/latest/download/HashiMemo-0.2.0-x86_64.AppImage) | AppImage (PGO) |

Os hashes estão em [SHA256SUMS.txt](https://github.com/weslinsx/hashimemo/releases/latest/download/SHA256SUMS.txt).

## Instalação

### Windows

1. Baixe o `setup.exe` e execute.
2. Instala em `%LOCALAPPDATA%\Programs\HashiMemo`, com atalho no Menu Iniciar — sem pedir administrador.
3. Para remover: Configurações → Aplicativos → HashiMemo.

O MSI faz a mesma instalação por usuário. O zip portátil é só extrair e abrir `hashimemo-app.exe`.

> Os executáveis ainda não são assinados, então o SmartScreen pode avisar. Use “Mais informações → Executar assim mesmo”. Assinatura de código está no roadmap.

### Arch Linux

```sh
sudo pacman -U hashimemo-0.2.0-1-x86_64.pkg.tar.zst
```

### Qualquer Linux (AppImage)

```sh
chmod +x HashiMemo-0.2.0-x86_64.AppImage
./HashiMemo-0.2.0-x86_64.AppImage
```

No Linux o app é Wayland nativo: no modo *docked* o rail mora numa `zwlr_layer_shell_v1` e reserva 360 px na borda direita (as janelas maximizadas param antes dele); nos modos *flutuante*, *maximizado* e *foco* vira uma janela xdg normal. Bandeja na área de notificação (StatusNotifierItem por D-Bus, sem GTK), atalho global `Ctrl+Alt+N` pelo portal `GlobalShortcuts` (o KDE pede confirmação uma vez), captura da janela ativa pelo `spectacle` e entrada por `text-input-v3` (IME). Sem layer-shell no compositor, o rail cai para janela normal e avisa nas configurações. A bolha Kami também funciona no Linux sobre layer-shell.

### KDE Plasma com tiling

Apps de tiling, como o Polonium, tratam a janela como qualquer outra. Para o HashiMemo não ser tiled, adicione `[Hh]ashi[Mm]emo` em *IgnoreWindowClasses*:

```sh
kwriteconfig6 --file kwinrc --group Script-polonium --key IgnoreWindowClasses \
  "$(kreadconfig6 --file kwinrc --group Script-polonium --key IgnoreWindowClasses), [Hh]ashi[Mm]emo"
qdbus6 org.kde.KWin /KWin reconfigure
```

## Primeiro uso

- **Notas:** `%USERPROFILE%\HashiMemo\notes` no Windows, `~/HashiMemo/notes` no Linux.
- **Configurações:** `%APPDATA%\com.wlx.hashimemo\settings.json` no Windows, `~/.config/com.wlx.hashimemo/settings.json` no Linux.
- O caminho das notas pode ser trocado em Configurações.

## CLI

O comando `hashimemo` acompanha o app (também no zip portátil):

| Comando | O que faz |
|---|---|
| `hashimemo list` | lista as notas |
| `hashimemo search <termo>` | busca no título e no corpo |
| `hashimemo read <id>` | imprime a nota |
| `hashimemo new <título>` | cria uma nota |
| `hashimemo edit <id>` | abre a nota no editor |
| `hashimemo context` | resumo para agentes de IA |
| `hashimemo path` | mostra a pasta de notas |

## Compilando

Requisitos: Rust stable (edition 2024). No Linux, as bibliotecas de desenvolvimento de X11/Wayland, GTK e AppIndicator.

```sh
cargo build --release --bins
```

Saída em `target/release`: `hashimemo-app` (janela) e `hashimemo` (CLI).

Testes:

```sh
cargo test
```

### Pacotes

- Windows: `powershell scripts/build-windows.ps1` gera o zip, o NSIS e o MSI.
- AppImage e pacote Arch: workflow em `.github/workflows/linux.yml`.
- PGO: `scripts/pgo.sh` no Linux e `scripts/pgo.ps1` no Windows (requer toolchain MSVC).

## Licença

GPL-3.0. Veja [LICENSE](LICENSE).

O mascote **Kami** e os ícones fazem parte do projeto.

---

Feito com Rust, egui e café.
