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
- Sync v1 implementado em `android-app/app/src/main/java/com/wlx/hashimemo/sync/`:
  - `WebDavClient` (OkHttp): PROPFIND Depth 0/1, GET, PUT, DELETE, MKCOL e HEAD; 401 para o ciclo sem retry; 5xx/timeout com 3 tentativas e backoff 2s/8s/30s.
  - `MultistatusParser` com `XmlPullParser` (kxml2 no teste JVM).
  - `SyncIndex` (Room): `path`, `sha256`, `etag`, `size`, `remote_name`, `last_sync_hash`, `deleted_at`, além de `device_id` e `last_full_sync`.
  - `SyncPlanner` faz três vias por `id`; `SyncEngine` grava de forma atômica, renomeia por `id`, pré-checa etag antes de PUT/DELETE, cria `.conflict-<device>-<stamp>.md` com id novo e sufixo `[conflito]`, e trata tombstones com confirmação.
- Testes unitários: 13/13 casos de `sync_cases.json` passam; `MultistatusParser` 2/2; `NoteFormat` 2/2.
- Integração dufs: `PROPFIND` raiz **207**; `_teste-sync.md` **PUT 201**, **GET 200** com conteúdo idêntico, **DELETE 204**, resíduo **404**. Nenhuma nota real foi alterada.
- Próximo: grupos/cores, pin, busca, checklists, toolbar Markdown/preview, e ligar o sync à UI/settings.
- Bolha, cofre e mídia entram depois desse núcleo.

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
- Segundo ciclo pelo cliente Android (`WebDavIntegrationTest`): `PROPFIND` raiz OK; `_teste-sync.md` PUT/PROPFIND/GET/DELETE OK; resíduo 404.
- Nenhuma nota real foi alterada; os arquivos de teste foram removidos.
- A raiz remota não tinha `.md` no momento do teste; o GET de nota real ficou `skipped`.

## Aparelho

- `com.wlx.hashimemo` desinstalado com sucesso.
- `rust.hashimemo` retornou `DELETE_FAILED_INTERNAL_ERROR`, mas não aparece mais em `pm list packages`.
- O aparelho está online para a próxima instalação.

## Bloqueios e decisões

- Divergência servidor x protocolo: o dufs **não devolve `getetag` no PROPFIND** (só `href`, `getcontentlength` e `getlastmodified`); `HEAD` e `GET` devolvem `Etag`. O cliente usa fallback `HEAD` por arquivo, o que preserva a semântica de etag opaco mas custa 1 request extra por nota por ciclo. Decisão pendente: incluir `getetag` no PROPFIND do dufs (lado servidor) ou aceitar o fallback no protocolo. Nada foi alterado no servidor.
- 401 não ocorreu nos testes.
- O protótipo não volta para o main; correções de servidor voltam para a sessão do servidor.
- Nenhum release ou push foi feito nesta etapa.
