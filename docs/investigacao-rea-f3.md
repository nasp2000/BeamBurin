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

## F3-interativo (ronda 2 autónoma, 2026-11-28)

### Contexto de execução

- Worker Windows dedicado, acesso SSH verificado; sessão `console` activa.
- Ronda autónoma via tarefa agendada interactiva (COM Task Scheduler,
  `LogonType=3` InteractiveToken, utilizador da sessão activa), sem observador
  humano/local.
- Processo anterior da ronda 1 terminado antes do arranque controlado.

### Estado processo/janela

- Tarefa agendada interactiva registada e executada com sucesso
  (`Last Result 267009` enquanto em execução; tarefa concluída depois).
- Processo observado: PID `9888`, `Responding=True`, executável no caminho de
  instalação conhecido no worker; hash SHA256 verificado contra registo externo
  congelado F0/F1 (fora do repo).
- UIAutomation (executada em tarefa agendada interactiva, para aceder à
  desktop/session interactiva) enumerou janela principal da aplicação.
- Foi observado diálogo de licenciamento/trial com controlos textuais legíveis
  por UIAutomation, incluindo opções de trial, activação, compra/extensão e
  saída.

### Diagnóstico de bloqueio

- Ao accionar "Start Your Free Trial" via UIAutomation InvokePattern, a
  aplicação apresentou um erro modal de sistema de licença com texto observado:
  falha de ligação ao servidor por erro de rede.
- Após fechar o erro modal, o diálogo de licença/trial permaneceu presente;
  não foi possível avançar para a interface operável sem conectividade de
  licença/servidor.
- A invocação do menu Help > "About ..." foi tentada; o menu Help foi
  enumerado por UIAutomation, mas a captura textual do diálogo About não ficou
  disponível de forma fiável antes do fecho dos diálogos. O título da janela
  principal incluiu um identificador de versão observado por UIAutomation;
  o valor literal foi mantido apenas em evidência externa (redigido no repo por
  política de clean-room).
- Ao fechar os diálogos de licença/ajuda via WindowPattern.Close, o processo
  terminou e não restaram janelas/processo da aplicação.

### Hash / identidade

- Hash SHA256 do executável no worker verificado contra registo externo
  congelado F0/F1: **coincide**.
- Confirmação visual completa de About não obtida por limitação do fluxo de
  licença/rede; versão observada apenas como evidência externa redigida.

### Evidência externa (fora do repo)

- Dumps UIAutomation/textuais da ronda 2 (janela principal, diálogo de licença,
  menus, erros modais, estado pós-fecho).
- Registo de execução de tarefas agendadas e estado de processo.
- Hash SHA256 verificado contra registo congelado externo.

### Observações P0/P1

| Item | Estado | Observação |
| --- | --- | --- |
| Sobrecorte (kerf/overcut) | BLOQUEADO | App não atingiu estado operável sem activação/licença por rede; nenhuma medição de runtime recolhida. |
| Perfuração (perforation) | BLOQUEADO | App não atingiu estado operável; nenhuma medição de runtime recolhida. |
| Potência min/máx | BLOQUEADO | App não atingiu estado operável; nenhuma medição de runtime recolhida. |
| Ordem/prioridade | BLOQUEADO | App não atingiu estado operável; nenhuma medição de runtime recolhida. |
| Biblioteca/material | BLOQUEADO | App não atingiu estado operável; nenhuma medição de runtime recolhida. |
| Trace múltiplo/pass-through | BLOQUEADO | App não atingiu estado operável; nenhuma medição de runtime recolhida. |

### Resultado

**Bloqueado por dependência de licença/rede.** A execução autónoma na sessão
activa via tarefa agendada interactiva tornou a janela observável por
UIAutomation, mas o fluxo de trial requer conectividade ao servidor de licença;
o erro modal impede atingir o estado operável para medir P0/P1. Fechar os
diálogos termina o processo.

### Próximos passos

1. Disponibilizar conectividade/licença válida no worker (ou ambiente offline
   activado previamente) para ultrapassar o diálogo de licença sem intervenção
   local; repetir ronda autónoma via tarefa agendada interactiva.
2. Após entrada no estado operável, confirmar About por UIAutomation/captura
   textual e só depois medir P0/P1 em cenários mínimos.
3. Manter evidência raw/visual fora do repo; registar no repo apenas
   comportamento observado neutro.
