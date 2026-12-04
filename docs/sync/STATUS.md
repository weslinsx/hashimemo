# Sync clients — status

Atualizado: 2026-12-04

## Servidor

- dufs pronto na tailnet: `https://ph-10d.tail6be179.ts.net:8450/`.
- Auth HTTP Basic por dispositivo; tokens ficam com o usuário em `/etc/ph10d/dufs.env`.
- A sessão do servidor é dona do ph-10d, `/srv/Arquivos` e do dufs. Nenhum cliente altera isso por SSH ou arquivo direto.
- Contrato: `docs/sync/protocol.md`; casos: `docs/sync/sync_cases.json`.

## Main

- `docs/sync/` é a única coisa do protótipo Android que permanece no main.
- Protótipo Android arquivado em branch/tag `android-prototype`.
- `android/` e o código Rust Android removidos do main.
- Trabalho novo em worktrees por plataforma.

## Android

- Worktree/branch `feat/android-app`, a partir do main limpo.
- Prioridade atual. Primeiro marco: projeto Gradle/Compose compilando, modelo de nota + frontmatter, lista e editor básicos.
- Sync, bolha, cofre e mídia entram depois do primeiro marco.

## Desktop

- Worktree/branch `feat/desktop-sync`, criado a partir do main limpo.
- Módulo `sync/` Rust e `hashimemo sync` ficam para depois do primeiro marco Android.

## Tokens

- Lidos apenas de `C:\Users\voxdata\.config\hashimemo\sync.env`.
- Valores nunca são impressos, logados ou versionados.
- App Android guardará no Keystore; desktop no keyring.

## Testes dufs

- Pendente: PROPFIND/GET de leitura e `_teste-sync.md` temporário (criado e apagado no mesmo ciclo), sem tocar nas notas reais.

## Bloqueios e decisões

- Sem bloqueios de contrato.
- O protótipo Android não volta para o main; correções de servidor voltam para a sessão do servidor.
