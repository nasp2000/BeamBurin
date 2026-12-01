# T51 — Lacunas para a primeira release

Estado: dossier de evidência, aberto em 2026-12-01, revisto contra o repo no
commit `c75061e`. Não altera código, testes, CI nem documentação existente.
Método: leitura direta de `src/`, `tests/`, `.github/` e `docs/`; nenhum build
local (proibição em `AGENTS.md:26-27`). As referências `caminho:linha` são ao
conteúdo atual do repo; a terminologia segue a regra neutra de `AGENTS.md:46-50`
e `tests/no_product_names.rs`.

Resumo: a engine tem testes unitários e de integração extensos, mas a prova de
release ainda assenta em (a) casos de UI planeados e não executados, (b) quatro
verificações de UI por presença de texto-fonte, (c) semânticas de G-code
explicitamente marcadas como pendentes e (d) um desvio entre a portabilidade
anunciada e a matriz de CI.

---

## 1. Testes em falta para a primeira release

### 1.1 Cobertura de UI: plano existe, veredito não

`docs/plano-testes-ui-app.md:3-7` identifica-se como documento de planeamento e
diz explicitamente «Nothing is implemented in this phase». O plano define 196
casos em 16 áreas, 21 deles manuais (`:130-133`), uma grelha de lacunas por área
(`:80-99`) e uma regra de saída que exige veredito por caso, reprodução de
falhas e ficheiros exportados inspeccionados (`:429-440`). Não há, no repo,
identificadores `UI-F…`/`UI-G…`/`UI-Z…` em `src/` ou `tests/`, nem tabela de
vereditos: o único artefacto é o plano. A contagem do plano também divergiu do
código: `docs/plano-testes-ui-app.md:70` regista 138 testes `egui_kittest`,
enquanto `src/app/tests.rs` contém 185 ocorrências de `#[test]` neste commit.
O plano é, portanto, um inventário de casos por executar, não uma suíte.

Prioridade obrigatória antes de fechar: os casos P0 de segurança de dados em
`docs/plano-testes-ui-app.md:419` — `UI-F02`, `F05`–`F09`, `UI-Z07`–`Z10` e
`UI-S14` (guarda de alterações não guardadas, save/recover/recent, reinício e
preferências corrompidas).

### 1.2 Fronteira de confiança do MCP HTTP sem teste de ponta a ponta

`src/mcp_http.rs:79-194` implementa o pedido HTTP: Bearer em `:112-121`, 401,
limitação de taxa em `:123-126`, 405/413 em `:127-134`, aplicação da política
com 403 em `:158-166` e auditoria em `:240-252`. A CLI recusa escutar fora de
loopback sem token em `src/cli.rs:369-397`. Os únicos testes do módulo cobrem
`is_loopback` e o balde de taxa (`src/mcp_http.rs:254-292`); o teste de CLI
`tests/cli_tests.rs:66-100` só verifica a parseagem das flags `mcp-http`. Não
existe teste que envie um pedido real e verifique 401/403/413/429 ou a linha de
auditoria sem token. É a lacuna de teste com maior impacto de segurança.

### 1.3 Quatro controlos de operação verificados por texto-fonte

`src/app/tests.rs:7192-7229` contém `g27_passthrough_tooltip…`,
`g03_perforation_controls…`, `g01_overcut_controls…` e
`g02_power_range_controls…`. Todos usam `include_str!("dialogs_operations.rs")`
e `source.contains(...)`: provam que uma string existe no ficheiro, não que o
campo altera a operação nem que o valor chega ao G-code. O próprio histórico
mostra a fragilidade: `c75061e` limitou-se a trocar uma destas asserções para
acompanhar a atribuição real em `src/app/dialogs_operations.rs:301`. Faltam
testes de interação no diálogo com verificação do objeto e do G-code.

### 1.4 Suites e perfis fora do gate por push

`tests/large_images.rs:16-19` e `tests/external_corpus.rs:423-425` estão
`#[ignore]`; só correm no workflow semanal `corpus.yml:3-5,50-54`. O de G-code
por push é `cargo nextest run …` em `.github/workflows/build.yml:160`, sem
`--ignored`. Os seis alvos de fuzz correm uma vez por semana, 60 s cada
(`.github/workflows/fuzz.yml:3-5,29-33`). Além disso, os testes correm em perfil
de debug, enquanto o perfil de release desliga `overflow-checks` e usa
`panic = "abort"` (`Cargo.toml:38-48`); a única prova do binário de release é o
smoke test Xvfb em `.github/workflows/build.yml:224-228`. Não há teste de
comportamento numérico extremo no binário de release.

### 1.5 Matriz que não cobre a plataforma anunciada

`README.md:11` e `AGENTS.md:11` anunciam Linux x86_64; a matriz de testes e de
build em `.github/workflows/build.yml:103-109,170-178` contém apenas Windows
x86_64 e Linux aarch64. Não há job que compile ou teste Linux x86_64, apesar de
`README.md:45` afirmar que existem verificações CI nessa plataforma.

---

## 2. Correções ainda precisas

### 2.1 Semântica de `cut-through`/sobrecorte pendente de observação

`src/operations/model.rs:174-185` documenta `cut_through_start_mm` e
`cut_through_end_mm` como «Assumption (F3 pending)». A implementação repete o
aviso em `src/gcode/job.rs:1978-1982` («runtime observation pending») e
`:2059-2067` (extensão final assumida para a frente). Os testes atuais medem a
própria implementação (por exemplo `src/gcode/job.rs:5401`), não a semântica
observada. A observação de runtime está bloqueada em
`docs/investigacao-rea-f3.md:8-11,30-35,145-151`, e os documentos de estado
`docs/plano-investigacao-rea.md:62-65` marcam G-01/G-02/G-03 como
«implementado no âmbito observável». Correção necessária: confirmar a semântica
quando a execução capturada estiver disponível e ajustar o `toolpath`, ou
registar a diferença como desvio deliberado com critério de aceitação. Enquanto
isso não acontece, nenhuma destas opções deve ser apresentada como validada.

### 2.2 Substituir as verificações de texto por verificações de comportamento

A correção de `c75061e` (uma linha em `src/app/tests.rs`) mostra que as
asserções de `include_str!` em `src/app/tests.rs:7192-7229` apenas acompanham o
código-fonte. Devem passar a exercitar os controlos em
`src/app/dialogs_operations.rs:265-303` e a verificar o efeito no G-code, com
os testes já existentes em `src/gcode/job.rs` como ponto de ligação. É uma
correção da própria prova, não uma funcionalidade nova.

### 2.3 Alinhar documentação, CI e especificação

Três desvios concretos, todos verificáveis no repo:

- `README.md:45` fala em verificações CI em Linux x86_64, mas
  `.github/workflows/build.yml:103-109,170-178` não as executa: acrescentar o
  job ou corrigir a afirmação.
- `AGENTS.md:4-5,54-59` define `PLAN.md` como especificação e exige a §33
  atualizada; não existe `PLAN.md` rastreado no repo (`git ls-files PLAN.md
  docs/PLAN.md` devolve vazio). Repor o
  plano ou retirar as referências.
- `docs/plano-testes-ui-app.md:70` regista 138 testes de UI contra os 185 atuais;
  atualizar o inventário quando o plano for executado.

### 2.4 Decidir o escopo de G-04 antes de rotular a release

`docs/plano-investigacao-rea.md:65` descreve a ordem de trabalho como parcial:
prioridade por objeto e ordenação «por direção» ficaram para observação de
runtime, que não aconteceu (`docs/investigacao-rea-f3.md:134-143`). Não há campo
de prioridade em `src/operations/model.rs` nem lógica correspondente em
`src/gcode/job.rs`. A correção não é inventar a funcionalidade, mas registar a
exclusão (ou a inclusão com critério aceite) na lista de limitações conhecidas
antes de fechar.

---

## 3. O que não foi testado nem validado

### 3.1 Fluxos de UI e casos manuais

Nenhum dos 196 casos de `docs/plano-testes-ui-app.md:130-133` tem veredito no
repo. Os 21 casos manuais estão listados em
`docs/plano-testes-ui-app.md:445-469`: incluem fecho real da janela, clipboard
do sistema, arrastar e largar, arranque/reinício, recuperação após crash
(`UI-Z10`), leitor de ecrã (`UI-Z12`) e navegação apenas por teclado (`UI-Z11`).
São também os casos que cobrem perda de dados (`docs/plano-testes-ui-app.md:419`),
portanto não podem ser dados como cobertos por `src/app/tests.rs`.

### 3.2 Correspondência de comportamento com a execução capturada

`docs/investigacao-rea-f3.md:30-35,134-151` lista sobrecorte, perfuração,
potência mínima/máxima, ordem, biblioteca e trace múltiplo sem medição de
runtime utilizável. A análise estática também ficou incompleta:
`docs/investigacao-rea-f1b.md:8-16,30-42,71-81` regista termos inconclusivos
(`max power`, `pass-through`, `sub-layer`) e xrefs/descompilação não
concluídos. As incógnitas gerais continuam em
`docs/plano-investigacao-rea.md:88-101`. Nada disto foi validado por execução.

### 3.3 Artefactos de release e portabilidade

O build gera apenas Windows x86_64 e Linux aarch64
(`.github/workflows/build.yml:170-178`), com retenção de 14 dias (`:230-236`) e
sem workflow de release (confirmado em `README.md:45` e `AGENTS.md:31-34`).
Não foi validado: o binário Linux x86_64 anunciado, a execução do `.exe` de
release com CRT estático em Windows (a flag está em
`.github/workflows/build.yml:218-222`, mas o smoke test corre só em Linux em
`:224-228`), nem qualquer verificação de integridade/artefacto pelo utilizador
final.

### 3.4 Servidor HTTP e perfis fora do gate

Não há pedido HTTP real nos testes (`src/mcp_http.rs:254-292`), logo não foram
validadas a recusa de token inválido, a política sobre pedidos encaminhados, os
limites 413/429 e a auditoria em `bridge-audit.log`
(`src/mcp_http.rs:112-126,158-166,240-252`). Também não há registo no repo das
últimas execuções completas de `corpus.yml` e `fuzz.yml` (`corpus.yml:50-54`,
`fuzz.yml:29-33`): as suítes existem, o resultado da execução não é evidência
deste dossier. Por último, o comportamento com `overflow-checks = false` e
`panic = "abort"` (`Cargo.toml:44-48`) não foi exercitado no binário de release.

---

## Proposta de fecho (T51 → fechado)

1. **Gate de testes — P0 primeiro.** Executar os casos
   `docs/plano-testes-ui-app.md:419` e registar veredito por caso segundo
   `:429-440`; acrescentar teste de pedido HTTP real para 401/403/413/429 e
   auditoria; converter os quatro testes de `include_str!`
   (`src/app/tests.rs:7192-7229`) em testes de interação com efeito no G-code;
   anexar uma execução completa de corpus e fuzz ao registo de release.
2. **Gate de correções.** Resolver o ponto 2.1 com observação da execução
   capturada ou desvio documentado e aceite; aplicar 2.2; alinhar 2.3; decidir
   2.4 por ordem explícita. Nenhum «Assumption (F3 pending)» pode continuar
   sem classificação no dossier de release.
3. **Gate de validação.** Preencher a grelha de vereditos do plano (o relatório
   detalhado fica fora da árvore pública, como exige
   `docs/plano-testes-ui-app.md:44-46`; o resumo neutro entra no repo). Incluir
   um job Linux x86_64 ou retirar a afirmação de `README.md:11,45`.
4. **Gate de release.** Só criar tag/release com ordem explícita: não existe
   fluxo nem autorização para isso (`README.md:45`, `AGENTS.md:31-34,44-45`).
   Os artefactos continuam a ser apenas os de CI; anexar checksums gerados pelo
   CI antes de qualquer distribuição.

**Critério de fecho deste item:** o dossier passa a ter uma linha de estado por
gate com data, commit e ponteiro para o relatório de vereditos; os desvios 2.1 e
2.4 estão classificados por escrito; a CI e a documentação concordam. O fecho
deste ficheiro não depende de build local nem de alteração de código.
