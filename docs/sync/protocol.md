# HashiMemo — protocolo de sincronização v1.1

Contrato único para desktop (Rust) e Android (Kotlin). Casos de teste em `sync_cases.json`.

v1.1 (2026-12-04): ETag passa a ser opcional; detecção de mudança usa tamanho + `Last-Modified`, com HEAD/GET pontual.

## Servidor

- Base: `https://ph-10d.tail6be179.ts.net:8450/` (tailnet; sem porta pública).
- Auth: HTTP Basic, usuário/token por dispositivo (fornecido pelo usuário; nunca versionar).
- WebDAV: `PROPFIND` (Depth 0/1), `HEAD`, `GET`, `PUT`, `DELETE`, `MKCOL`. Sem `LOCK`/`PROPPATCH`.
- `ETag` é opaco: comparar string, nunca ordenar. `Last-Modified` tem granularidade de 1 s.
- O dufs não devolve `getetag` no `PROPFIND`; `HEAD` e `GET` devolvem `Etag`. Ausência de ETag não é erro.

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
  etag,              # etag remoto do último sync; pode ser null
  size,              # tamanho remoto no último sync
  remote_mtime,      # Last-Modified remoto no último sync
  remote_name,       # nome remoto no último sync
  last_sync_hash,    # baseline para três vias
  deleted_at         # tombstone local; null se existe
}
last_full_sync       # timestamp ISO
```

## ETag e detecção de mudança

1. A fonte primária de mudança remota é `getcontentlength` + `getlastmodified` do `PROPFIND`.
2. `HEAD`/`GET` só quando:
   - (a) tamanho ou `Last-Modified` divergem do índice;
   - (b) antes de `PUT`/`DELETE` condicional;
   - (c) o `getlastmodified` remoto está a menos de 2 s do início do ciclo (granularidade de 1 s).
3. Nunca fazer `HEAD` em todos os arquivos a cada ciclo. Se tamanho e `Last-Modified` são iguais aos do índice, pular o arquivo.
4. `ETag` continua sendo usado quando vier de `HEAD`/`GET` para confirmar antes de escrever ou apagar; ausência não é erro.
5. `HEAD` com `401` para o ciclo, como no `PROPFIND`.

## Ciclo de sync (um dispositivo)

1. Adquirir lock local (um sync por vez). Se offline, sair sem erro visível.
2. `PROPFIND Depth: 1` na raiz. Montar mapa `remote_name -> {size, last_modified, etag?}`.
3. Para cada `.md` remoto novo, com tamanho diferente do índice, com `Last-Modified` diferente do índice, ou com `Last-Modified` a menos de 2 s do início do ciclo: `HEAD` para obter `ETag` (quando disponível) e `GET` para arquivo temporário, calcular `sha256`, ler `id`. Se tamanho e `Last-Modified` são iguais aos do índice, não fazer `HEAD` nem `GET`.
4. Para cada `.md` local: calcular `sha256`; comparar com `last_sync_hash`.
5. Resolver por `id` (três vias):
   - remoto mudou, local não → gravar remoto localmente (escrita atômica) e atualizar baseline, tamanho, mtime e etag.
   - local mudou, remoto não → `PUT` do local; atualizar etag/baseline com a resposta ou novo `PROPFIND`.
   - ambos mudaram e `sha256` igual → só atualizar baseline/etag/size/mtime.
   - ambos mudaram e hash difere → conflito (abaixo).
   - local novo (sem id no índice e sem par remoto) → `PUT`.
6. Rename: mesmo `id` com `remote_name` diferente do índice → renomear o arquivo local; se o conteúdo também mudou, tratar como edição depois do rename.
7. Deleção: ver tombstones.
8. Atualizar índice e `last_full_sync`. Liberar lock.

`PUT`/`DELETE` não têm garantia de `If-Match` no servidor. Antes de escrever, repetir `PROPFIND Depth: 0` do alvo e, se o `ETag` não vier, `HEAD`; comparar `ETag` (quando presente) e tamanho/`Last-Modified` com o observado. Se mudou, abortar o item e deixar para o próximo ciclo (não sobrescrever).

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
  - o tamanho e o `Last-Modified` remotos são os do último sync, e
  - o `ETag`, quando disponível, é o mesmo do último sync, e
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

- `401` em `PROPFIND`, `HEAD`, `GET`, `PUT` ou `DELETE`: parar o ciclo, marcar “token inválido”; não repetir em loop.
- `5xx`/timeout: até 3 tentativas com backoff 2s/8s/30s; depois abortar o ciclo.
- Um item com erro não bloqueia os demais; registrar por `id`.
- Limite de 500 arquivos `.md` por ciclo; acima disso, paginar por `PROPFIND` e continuar no próximo.
- Relógio do dispositivo não decide nada; só `sha256`, `id`, tamanho, `Last-Modified` e `ETag` (quando presente).

## Segurança

- Token no Keychain/Credential Manager (desktop) e Android Keystore; nunca em log, arquivo versionado ou telemetria.
- Toda comunicação pela tailnet com TLS; nenhum fallback HTTP público.
- Notas protegidas: campos cifrados do frontmatter são opacos; sync copia bytes sem decifrar.
