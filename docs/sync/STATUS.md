# Sync clients — status

Atualizado: 2026-12-04

## Servidor

- dufs pronto na tailnet: `https://ph-10d.tail6be179.ts.net:8450/`.
- Auth HTTP Basic por dispositivo; tokens ficam com o usuário em `/etc/ph10d/dufs.env`.
- A sessão do servidor é dona do ph-10d, `/srv/Arquivos` e do dufs. Nenhum cliente altera isso por SSH ou arquivo direto.
- Contrato: `docs/sync/protocol.md`; casos: `docs/sync/sync_cases.json`.

## Main

- `47e7904` — contrato, casos e status.
- `09e12e0` — remoção do protótipo Android; a árvore do main voltou ao release `967fbfc` + docs.
- Protótipo arquivado em branch `android-prototype` e tag `android-prototype` (`788fc7c`).
- `android/` e `src/platform_android.rs` não existem no main.
- Worktrees:
  - `D:\Projetos\hashimemo-wt-android` — branch `feat/android-app`.
  - `D:\Projetos\hashimemo-wt-desktop` — branch `feat/desktop-sync`.

## Android

- Worktree/branch `feat/android-app`, commit `3d9769a`.
- Primeiro marco concluído: `android-app/` compila com Gradle/AGP/Kotlin cacheados, sem Rust nem NDK.
- Inclui: tema Material 3 (claro/escuro), `Note` + frontmatter YAML, repositório de arquivos Markdown em `files/notes`, lista, editor título/corpo, BackHandler e teste unitário de round-trip.
- Verificado no aparelho: APK instalado, nota criada e salva em `files/notes/<id>.md` com frontmatter e corpo corretos; lista recarrega.
- Build: `assembleDebug` OK; `testDebugUnitTest` OK.
- Próximo: grupos/cores, pin, busca, checklists, toolbar Markdown/preview.
- Sync, bolha, cofre e mídia entram depois desse núcleo.

## Desktop

- Worktree/branch `feat/desktop-sync` criado, sem alterações ainda.
- Módulo `sync/` Rust e `hashimemo sync` ficam para depois do primeiro marco Android.

## Tokens

- Lidos apenas de `C:\Users\voxdata\.config\hashimemo\sync.env`.
- Variáveis presentes: URL, token desktop e token Android.
- Valores nunca foram impressos, logados ou versionados.
- App Android guardará no Keystore; desktop no keyring.

## Testes dufs

Executado em 2026-12-04 com o token desktop:

- `PROPFIND Depth: 1` na raiz: **207**.
- `_teste-sync.md`: não existia; **PUT 201**; **GET 200** com conteúdo correto; **DELETE 204**; nova consulta **404**.
- Nenhuma nota real foi alterada; o arquivo de teste foi removido.

## Aparelho

- `com.wlx.hashimemo` desinstalado com sucesso.
- `rust.hashimemo` retornou `DELETE_FAILED_INTERNAL_ERROR`, mas não aparece mais em `pm list packages`.
- O aparelho está online para a próxima instalação.

## Bloqueios e decisões

- Sem bloqueio de contrato ou servidor.
- O protótipo não volta para o main; correções de servidor voltam para a sessão do servidor.
- Nenhum release ou push foi feito nesta etapa.
