# Sync clients — status

Atualizado: 2026-12-04

## Servidor

- dufs pronto na tailnet: `https://ph-10d.tail6be179.ts.net:8450/`.
- Auth HTTP Basic por dispositivo; tokens ficam com o usuário em `/etc/ph10d/dufs.env`.
- A sessão do servidor é dona do ph-10d, `/srv/Arquivos` e do dufs. Nenhum cliente altera isso por SSH ou arquivo direto.
- Pasta canônica atual: `/srv/Arquivos/documentos/HashiMemo Notes` (renomeada em 2026-12-04; health e compose já apontam para ela, base URL inalterado).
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

- Worktree/branch `feat/android-app`, commits `3d9769a` (UI), `bbd8c88` (sync), `e358a76` (gating v1.1), `d40d9df` (UI/sync no app), `fed43a1` (correção de arquivo por id/frontmatter) e `5d93326` (conflito usa bytes locais + BOM).
- Primeiro marco concluído: `android-app/` compila com Gradle/AGP/Kotlin cacheados, sem Rust nem NDK.
- Inclui: tema Material 3 (claro/escuro), `Note` + frontmatter YAML, repositório de arquivos Markdown em `files/notes`, lista, editor título/corpo, BackHandler e teste unitário de round-trip.
- Verificado no aparelho: APK instalado, nota criada e salva em `files/notes/<id>.md` com frontmatter e corpo corretos; lista recarrega.
- Build: `assembleDebug` OK; `testDebugUnitTest` OK.
- Sync v1 implementado em `android-app/app/src/main/java/com/wlx/hashimemo/sync/`:
  - `WebDavClient` (OkHttp): PROPFIND Depth 0/1, GET, PUT, DELETE, MKCOL e HEAD; 401 para o ciclo sem retry; 5xx/timeout com 3 tentativas e backoff 2s/8s/30s.
  - `MultistatusParser` com `XmlPullParser` (kxml2 no teste JVM).
  - `SyncIndex` (Room): `path`, `sha256`, `remote_etag` (nullable), `remote_size`, `remote_mtime`, `remote_name`, `last_sync_hash`, `deleted_at`, além de `device_id` e `last_full_sync`.
  - `SyncPlanner` faz três vias por `id`; `SyncEngine` grava de forma atômica, renomeia por `id`, pré-checa etag antes de PUT/DELETE, cria `.conflict-<device>-<stamp>.md` com id novo e sufixo `[conflito]`, e trata tombstones com confirmação.
- Testes unitários: 13/13 casos de `sync_cases.json` passam; `MultistatusParser` 2/2; `NoteFormat` 2/2.
- Integração dufs: `PROPFIND` raiz **207**; `_teste-sync.md` **PUT 201**, **GET 200** com conteúdo idêntico, **DELETE 204**, resíduo **404**. Nenhuma nota real foi alterada.
- Protocolo v1.1 aplicado no Android: Room guarda `remote_size`, `remote_mtime` e `remote_etag`; o ciclo pula sem `HEAD` quando tamanho e mtime não mudam; `HEAD`/`GET` só nas três hipóteses; 401 em `HEAD` encerra o ciclo.
- Testes de gating com `RemoteStore` fake: inalterado **0 HEAD**; tamanho mudou **1 HEAD + GET**; mtime mudou **1 HEAD + GET**; mtime a menos de 2 s **1 HEAD e 0 GET**; 401 em `HEAD` encerra. Os 13 casos de `sync_cases.json` continuam passando.
- App ligado ao sync: tela **Sincronização** (URL, usuário, token), token cifrado com AES-GCM e chave no AndroidKeyStore (nunca em SharedPreferences), sync automático no start, botão na barra e WorkManager periódico de 15 min com rede.
- E2E no aparelho (2026-12-04): APK instalado, configurado com usuário `phone`, sync manual retornou **1 up · 0 down · 0 conflito · 0 erro**; servidor passou a ter 1 `.md` (`2e8d597b…`, a nota "Teste Android"); job `#SyncWorker#` agendado; sem crash.
- Correção do bug de arquivo duplicado (`fed43a1`): salvar procura o arquivo pelo `id` e sobrescreve preservando o nome baixado; lista e load deduplicam por `id`. Frontmatter preserva `created`, campos extras e mantém `updated` em ISO; teste de regressão cobre nome remoto diferente do id.
- Regressão no aparelho: `_e2e-desktop.md` editado e salvo continuou como um único arquivo (sem `e2e-20261204-02.md`), `created` preservado, reabertura sem crash; sync automático subiu **1 up** e o servidor manteve o mesmo nome e o `created`.
- Conflito corrigido (`5d93326`): o engine captura os bytes locais **antes** de gravar o remoto; `ConflictAction.localPath` identifica o arquivo; o `.conflict-…md` recebe o conteúdo local pré-sync, só com id novo e título `[conflito]`. Teste de regressão garante body local no arquivo e no PUT.
- BOM: `NoteFormat` agora ignora BOM no início do arquivo; antes uma nota com BOM era tratada como `missing_id`.
- Conflito validado no aparelho: base remota, edição local, edição remota do mesmo id → `_conflito-teste.conflict-…md` com **REMOTE-BASE LOCAL-EDIT**, `_conflito-teste.md` com **REMOTE-EDIT**, e o servidor recebeu a cópia de conflito com o body local. Limpeza: 2 DELETE 204, servidor 0 `.md`, aparelho vazio, 0 up/0 down/0 erro.
- Reteste do usuário confirmou o conflito: `_conflito-reteste.conflict-…-20261204-1310.md` com id novo `a67194de…`, título `[conflito]` e body `BASE-MOBILE + LOCAL-EDIT`; original com `REMOTE-EDIT`; servidor com a cópia local e `created` preservado.
- **E2E Android completo validado em 2026-12-04**: download, upload, edição local, conflito (arquivo `.conflict` com a versão local pré-sync) e deleção remota propagada. Limpeza final: servidor 0 `.md`, aparelho vazio, 0 up/0 down/0 conflito.
- Próximo: grupos/cores, pin, busca, checklists e toolbar Markdown/preview.
- Bolha, cofre e mídia entram depois desse núcleo.

## Protocolo v1.1

- ETag é opcional. Fonte primária de mudança: `getcontentlength` + `getlastmodified` do `PROPFIND`.
- `HEAD`/`GET` só quando tamanho ou mtime mudam, antes de `PUT`/`DELETE`, ou mtime a menos de 2 s do início do ciclo. Nunca `HEAD` em todos os arquivos.
- Usuário confirmou no dufs: `PROPFIND` com getetag explícito devolve apenas displayname, tamanho, mtime e resourcetype. Não haverá troca de servidor.
- Android: v1.1 implementada com gating e testes de contagem de `HEAD`.
- Desktop: v1.1 implementada com a mesma regra de gating.

## Desktop

- Worktree/branch `feat/desktop-sync`, commit `1595bb0`.
- `src/sync/`: planner três vias por `id`, engine com gating v1.1, índice JSON (`device_id`, `remote_etag`, `remote_size`, `remote_mtime`, `remote_name`, `last_sync_hash`, `deleted_at`), cliente WebDAV (ureq + native-tls) e parser quick-xml.
- Token do desktop fica no **keyring do sistema** (Windows Credential Manager; Secret Service no Linux), nunca no `settings.json`. A UI tem campo de token, servidor/usuário em Settings, botão na rail e status do último ciclo.
- Mídia sob demanda: notas abertas baixam `media/<arquivo>` ausente, com cache por nome+tamanho e limite de 25 MB; falha de mídia não apaga nem bloqueia a nota.
- `hashimemo sync` também usa `HASHIMEMO_DUFS_URL`, `HASHIMEMO_DUFS_USER` e `HASHIMEMO_DUFS_DESKTOP_TOKEN` para uso headless; índice em `sync-index.json` ao lado do config.
- Testes: 13/13 casos de `sync_cases.json`; 5 gating (0 HEAD inalterado, 1 HEAD em size/mtime, 1 HEAD sem GET para mtime <2 s, 401 encerra); 2 parser; 4 mídia (download+cache, >25 MB, path traversal, remoto ausente).
- Integração real reexecutada após o rename da pasta: `PROPFIND` raiz OK; `_teste-sync.md` PUT/GET/DELETE OK; resíduo 404.
- Pendente: teste de restore quando o PC `10.0.0.100` estiver ligado.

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

- Decisão 2026-12-04: aceitar ETag opcional e fallback `HEAD` no protocolo v1.1; o servidor dufs não será alterado.
- Sem pendência de gating no Android; índice Room já persiste tamanho, mtime e etag remotos.
- 401 não ocorreu nos testes reais; coberto pelo fake e pelo caso 13.
- O protótipo não volta para o main; correções de servidor voltam para a sessão do servidor.
- Nenhum release ou push foi feito nesta etapa.
