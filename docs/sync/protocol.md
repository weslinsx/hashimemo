# HashiMemo — protocolo de sincronização v1

Contrato único para desktop (Rust) e Android (Kotlin). Casos de teste em `sync_cases.json`.

## Servidor

- Base: `https://ph-10d.tail6be179.ts.net:8450/` (tailnet; sem porta pública).
- Auth: HTTP Basic, usuário/token por dispositivo (fornecido pelo usuário; nunca versionar).
- WebDAV: `PROPFIND` (Depth 0/1), `GET`, `PUT`, `DELETE`, `MKCOL`. Sem `LOCK`/`PROPPATCH`.
- `ETag` é opaco: comparar string, nunca ordenar. `Last-Modified` serve só para diagnóstico.

## Layout remoto

```
/
  YYYY-MM-DD-<slug>.md     # notas; nome pode mudar, o id manda
  media/<arquivo>          # anexos; baixados sob demanda
```

- O nome do arquivo é cosmético. A identidade é o campo `id` do frontmatter YAML.
- Nota sem `id` é ignorada e reportada como erro de dados (não sincroniza).

## Índice local (por dispositivo)

Persistir em JSON (desktop) ou Room (Android):

```
device_id            # uuid persistido na instalação
entries[id] = {
  path,              # caminho local relativo
  sha256,            # hash do último conteúdo conhecido
  etag,              # etag remoto do último sync
  size,
  remote_name,       # nome remoto no último sync
  last_sync_hash,    # baseline para três vias
  deleted_at         # tombstone local; null se existe
}
last_full_sync       # timestamp ISO
```

## Ciclo de sync (um dispositivo)

1. Adquirir lock local (um sync por vez). Se offline, sair sem erro visível.
2. `PROPFIND Depth: 1` na raiz. Montar mapa `remote_name -> {etag, size, last_modified}`.
3. Para cada `.md` remoto novo ou com `etag` diferente do índice: `GET` para arquivo temporário, calcular `sha256`, ler `id`.
4. Para cada `.md` local: calcular `sha256`; comparar com `last_sync_hash`.
5. Resolver por `id` (três vias):
   - remoto mudou, local não → gravar remoto localmente (escrita atômica) e atualizar baseline.
   - local mudou, remoto não → `PUT` do local; atualizar etag/baseline com a resposta ou novo `PROPFIND`.
   - ambos mudaram e `sha256` igual → só atualizar baseline/etag.
   - ambos mudaram e hash difere → conflito (abaixo).
   - local novo (sem id no índice e sem par remoto) → `PUT`.
6. Rename: mesmo `id` com `remote_name` diferente do índice → renomear o arquivo local; se o conteúdo também mudou, tratar como edição depois do rename.
7. Deleção: ver tombstones.
8. Atualizar índice e `last_full_sync`. Liberar lock.

`PUT`/`DELETE` não têm garantia de `If-Match` no servidor: antes de escrever, repetir `PROPFIND Depth: 0` do alvo e comparar o `etag` com o observado. Se mudou, abortar o item e deixar para o próximo ciclo (não sobrescrever).

## Conflito

Quando local e remoto mudaram o mesmo `id` com hash diferente:

1. Baixar o remoto e gravar no caminho original.
2. Gravar o conteúdo local como `<nome-sem-md>.conflict-<device_id>-<YYYYMMDD-HHMM>.md`.
3. No arquivo de conflito, trocar o `id` por um UUID novo e acrescentar ` [conflito]` ao título.
4. Enviar o arquivo de conflito com `PUT`.
5. Atualizar o índice: original aponta para o remoto; conflito entra como nota nova.

Nunca descartar bytes: se o upload do conflito falhar, manter o arquivo local e registrar erro.

## Deleção

- Apagar localmente cria tombstone `{id, deleted_at, last_sync_hash}`; o arquivo remoto só é apagado se:
  - o `id` existe no índice remoto, e
  - o `etag` remoto é o mesmo do último sync, e
  - nenhum outro dispositivo alterou o conteúdo (`sha256` remoto == `last_sync_hash`).
- Caso contrário, o remoto vence: baixar de volta e remover o tombstone.
- Remoto apagado e local inalterado → apagar local (mover para `.trash/` local por 30 dias é opcional).
- Tombstones expiram do índice após 30 dias.

## Mídia

- Referências no corpo apontam para `media/<arquivo>`.
- `.md` sincroniza sempre; mídia é baixada quando a nota é aberta.
- Limite por arquivo: 25 MB; acima disso, mostrar aviso e não baixar automaticamente.
- Upload de mídia é feito ao salvar a nota; nunca apagar mídia remota por ausência local.
- Cache local por hash; não rebaixar arquivo com mesmo nome e tamanho.

## Erros e limites

- `401`: parar o ciclo, marcar “token inválido”; não repetir em loop.
- `5xx`/timeout: até 3 tentativas com backoff 2s/8s/30s; depois abortar o ciclo.
- Um item com erro não bloqueia os demais; registrar por `id`.
- Limite de 500 arquivos `.md` por ciclo; acima disso, paginar por `PROPFIND` e continuar no próximo.
- Relógio do dispositivo não decide nada; só `sha256`, `etag` e `id`.

## Segurança

- Token no Keychain/Credential Manager (desktop) e Android Keystore; nunca em log, arquivo versionado ou telemetria.
- Toda comunicação pela tailnet com TLS; nenhum fallback HTTP público.
- Notas protegidas: campos cifrados do frontmatter são opacos; sync copia bytes sem decifrar.
