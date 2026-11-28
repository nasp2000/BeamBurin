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

## Próximos passos quando houver acesso interactivo

1. Confirmar versão no diálogo About e congelar/verificar hash antes de qualquer
   comparação.
2. Capturar e medir os itens P0/P1 em cenários mínimos reproduzíveis, registando
   apenas comportamento observado.
3. Actualizar este registo com tabela neutra de observações e evidência externa
   fora do repo.
