# Investigação REA — F3 (bloqueado, observação de runtime)

Data: 2026-11-28. Tentativa no worker Windows dedicado (acesso SSH verificado).
Objetivo: observação de runtime dos itens P0/P1 (sobrecorte, perfuração,
potência min/máx, ordem, biblioteca, trace múltiplo), com confirmação no About
e hash congelado antes de comparação.

## Estado

**Bloqueado.** Não foi possível obter observações de runtime utilizáveis nesta
sessão.

## Pré-condições verificadas (fora do repo)

- Worker Windows online e acessível por SSH.
- Artefacto de referência presente no worker e hash SHA256 verificado contra o
  registo externo congelado (F0/F1).
- Não foi observado processo/janela da aplicação após tentativas de arranque.

## Tentativas e erro observado

- Arranque interactivo solicitado por tarefa agendada no worker: a tarefa
  executou mas terminou com `Last Result: -1073741515` (`0xC0000135`), sem
  processo visível com janela.
- Não houve acesso a UI interactiva remota utilizável nesta sessão para
  confirmar About, capturar diálogos ou medir comportamento.
- Por segurança clean-room, não foram inferidas medições de runtime a partir de
  análise estática.

## Impacto

- Itens F3 P0/P1 permanecem sem evidência de runtime: sobrecorte, perfuração,
  potência min/máx, ordem, biblioteca, trace múltiplo.
- Os valores por omissão/limites/semântica dependentes de runtime continuam
  desconhecidos até observação efectiva.

## F3-interativo (ronda 1, 2026-11-28)

### Contexto de execução

- Worker Windows dedicado, acesso SSH verificado.
- Sessão activa confirmada (`console`, utilizador activo, estado `Active`).
- Tentativa de arranque na sessão activa via execução interactiva na sessão 1.

### Estado processo/janela

- Processo observado após arranque: PID `3188`, processo presente,
  `Responding=True`, sem `MainWindowTitle` reportado.
- Não foram enumeradas janelas visíveis associadas ao processo; enumeração de
  handles de topo para o PID não devolveu entradas visíveis.
- Não foram observados eventos recentes de crash/erro de aplicação nos registos
  Windows consultados no intervalo da tentativa.
- Não foi possível obter inspecção textual por UIAutomation nem confirmar o
  diálogo About porque não houve janela/árvore UI observável.

### Hash / identidade

- O hash SHA256 do executável no worker foi verificado contra o registo externo
  congelado (F0/F1), fora do repo; valor mantido apenas em evidência externa.
- Como não houve janela/About observável, a confirmação visual de versão na UI
  não foi possível nesta ronda.

### Evidência externa (fora do repo)

- Registo de estado processo/janela (texto).
- Enumeração de janelas/handles visíveis.
- Registo de eventos de aplicação/erro no intervalo da tentativa.
- Hash SHA256 do executável verificado contra registo congelado externo.

### Observações P0/P1

| Item | Estado | Observação |
| --- | --- | --- |
| Sobrecorte (kerf/overcut) | BLOQUEADO | Sem janela/UI observável; nenhuma medição de runtime recolhida. |
| Perfuração (perforation) | BLOQUEADO | Sem janela/UI observável; nenhuma medição de runtime recolhida. |
| Potência min/máx | BLOQUEADO | Sem janela/UI observável; nenhuma medição de runtime recolhida. |
| Ordem/prioridade | BLOQUEADO | Sem janela/UI observável; nenhuma medição de runtime recolhida. |
| Biblioteca/material | BLOQUEADO | Sem janela/UI observável; nenhuma medição de runtime recolhida. |
| Trace múltiplo/pass-through | BLOQUEADO | Sem janela/UI observável; nenhuma medição de runtime recolhida. |

### Resultado

**Bloqueado (parcialmente diagnosticado).** O executável arranca como processo
na sessão activa, mas não apresenta janela observável nesta ronda; sem UI não é
possível confirmar About nem medir itens P0/P1.

### Próximos passos

1. Repetir na consola interactiva local/VNC do worker com observador humano ou
   ferramenta de captura visual externa, confirmando se aparece janela, diálogo
   de licenciamento, splash ou erro gráfico.
2. Se surgir janela, confirmar About e verificar hash antes de qualquer
   comparação; só depois recolher itens P0/P1 em cenários mínimos.
3. Capturar evidência visual apenas fora do repo; no repo manter apenas registo
   neutro observado.
