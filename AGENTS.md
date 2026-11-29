# HashiMemo — regras locais

## UI em Rust (egui)

- Animações a 60 fps: `transform`/opacidade, `request_repaint` só enquanto anima,
  `dt` clampado (máx. 0.05 s) e nada de cálculo por frame fora do `update`.
- Respeitar `reduce_motion`: duração 0 e valor final direto.
- Sem WebView, HTML ou runtime de navegador. Toda a UI é desenhada em egui.
- Antes de mexer em componente visual, comparar com a referência de layout do app
  e medir o resultado por pixel.

## Dados

- `.md` é o formato canônico; a CLI e o acesso por arquivo não podem quebrar.
- Gravação atômica, backup antes de reescrever notas e nunca apagar dados sem pedido.
