# Plano de investigação com REA, rust-anything e craft-anything

Estado: plano aprovado para execução por lotes. Este documento **não contém
código** e não altera comportamento: define o que falta cobrir face à
referência, que ferramenta responde a cada pergunta, os comandos, a ordem e o
que corre no Raspberry Pi 4 e o que exige o worker Windows.

Regra de nomenclatura: o artefacto analisado é sempre **«a referência»**. O
teste `tests/no_product_names.rs` falha se o nome do produto, caminhos com esse
nome ou nomes de pasta aparecerem em `docs/`, `src/`, `tests/`, `scripts/` ou
no histórico git. Os caminhos reais do artefacto vivem nas notas externas
(`~/Code/beamburin-notes/` e `~/Code/rea-work/`), nunca aqui.

Regra de âmbito: a referência é uma aplicação comercial de preparação de laser
com controlo de máquina, câmara, rotativo e galvo. O BeamBurin prepara o
trabalho e entrega um ficheiro; tudo o que seja ligar, enviar, fazer homing ou
configurar controlador está fora (AGENTS.md, PLAN §1.3). Só se investiga o que
cai dentro do âmbito: desenho, operações, parâmetros, imagens, pré-visualização
e exportação.

Método clean room: observa-se o artefacto entregue, escreve-se primeiro o
comportamento esperado em notas externas, implementa-se de raiz em Rust com
egui. Não se copia código, texto, ícone, layout nem recurso do artefacto.

---

## 1. Base de partida (medida em 2026-11-23)

| Facto | Valor medido |
|---|---|
| Artefacto da referência | PE32+ x86-64, 23 566 248 B, `sha256 a3fe810e…c9368d` |
| Símbolos privados | PDB de 17 715 200 B, ao lado do executável |
| Versão declarada | 2.0.02 no ChangeLog incluído (confirmar no diálogo About em runtime) |
| Runtime | Qt 6 nas importações (Widgets/Core/Gui/Xml/PrintSupport); as DLLs Qt5 do diretório são sobras de instalação anterior — 55 DLLs importadas, 76 entradas |
| Traduções | 25 ficheiros `.qm` (~18 MB) — catálogo de texto de UI mais barato que existe |
| BeamBurin | 98 362 linhas Rust, versão 0.1.0, `master`, CI como única verificação |
| Já portado (T32) | 7 itens: janelas alinhadas, painel redimensionável, diálogos de ficheiro, zoom gradual, *vectorize* + *trace centerline*, seleção sem linha dupla, *Adjust Image* |
| REA | CLI 6.8.0 em `~/.local/bin/rea`, MCP com 229 ferramentas, Ghidra 12.1.4 + JDK 25 no Pi |
| craft-anything | MCP com toolsets `core` (37), `native` (55), `formats` (36), `runtime` (14), `application` (17) |
| rust-anything | porta TS/JS, Python, C, Go, Ruby, Java, Kotlin → Rust; **não lê C++ nem binários** |
| Pi 4B | 4 núcleos, 7 GB (≈2,8 GB livres), Debian 13 aarch64 |
| Worker Windows | `100.78.156.123`, Tailscale «relay mad; offline, last seen 8h ago», SSH em timeout → **pendente** |

Consequência imediata: a referência é C++/Qt, portanto o rust-anything não se
aplica ao artefacto; só entra quando houver uma implementação de referência
numa linguagem suportada (ver §3.3). Toda a análise do binário é REA +
craft-anything.

---

## 2. (a) Cobertura: o que falta, por prioridade

Ponto de partida confirmado por leitura do código (`grep` em `src/`, 0
ocorrências = ausente) e por cadeias do artefacto (extraídas das traduções,
guardadas fora do repo). A varredura F1/F2 fecha a lista; estes itens são os
que já se sabe que faltam e servem para dimensionar os lotes.

### P0 — corta mal o trabalho ou falta controlo de qualidade

| ID | Área | O que a referência tem | Estado no BeamBurin | Onde investigar |
|---|---|---|---|---|
| G-01 | Contornos fechados | **Sobrecorte (%)**: na última passagem, continua a cortar para além do ponto final | **Implementado no âmbito observável**: `overcut` em mm ou %, emitido uma só vez depois das passagens; 0 reproduz o G-code atual; negativo recusado; teste mede a extensão a partir do ponto de fecho | REA estático (campo no diálogo de operação) + runtime para medir a fórmula |
| G-02 | Potência | **Potência mínima e máxima** com limitação por operação | **Implementado no âmbito observável**: `min_power` opcional por operação; `power` é o teto; S nunca sai de [mín, máx]; mínimo > máximo recusado; projeto antigo sem o campo inalterado | REA + runtime no worker (ver quantização de S) |
| G-03 | Corte | **Modo de perfuração**: alterna cortar/não cortar (corte tracejado) | **Implementado no âmbito observável**: `perforation` com comprimento/intervalo por operação, traços ancorados no início, tabs com precedência e padrão maior que o contorno vira um traço com aviso; UI/MCP/persistência e testes de traços | REA (parâmetros) + runtime (espaçamento real no G-code) |
| G-04 | Ordem | **Prioridade por objeto** («desenhar este objeto primeiro») e diálogo de **otimização de corte** (ordem, ida e volta, viagens) | **Parcial/implementado no âmbito observável**: opções de trabalho expostas (velocidade de deslocação, ordenação assistida, deslocar para origem, origem, remover sobreposições) em UI/MCP/preset; remoção de sobreposições corta troços colineares cobertos uma só vez por operação/potência. Prioridade por objeto e «por direção» ficam para observação de runtime (sem semântica inventada). | REA + runtime (comparar ordem de saída em desenho de teste) |

### P1 — funcionalidade visível em falta

| ID | Área | O que a referência tem | Estado no BeamBurin | Onde investigar |
|---|---|---|---|---|
| G-05 | Biblioteca | **Biblioteca de artes**: formas reutilizáveis, formato próprio, arrastar entre bibliotecas | **Implementado**: biblioteca própria (`art_library.json`), adicionar seleção, arrastar/colocar no projeto, renomear e apagar; ficheiro inválido não corrompe; round-trip testado | REA (formato e fluxo) + craft-anything `formats` |
| G-06 | Duplicação | **Copiar ao longo de um caminho** | **Implementado**: `ArrayLayout::Path` (N cópias, offset inicial, espaçamento ou distribuição uniforme, orientação tangente opcional) com UI/MCP e testes de contagem/posições | REA (parâmetros: nº, orientação, «selecionar resultado») |
| G-07 | Imagem | **Trace de vários ficheiros** com as mesmas definições | **Implementado**: batch trace com mesmas opções, um objeto por imagem, falhas por ficheiro reportadas; UI/MCP/editor; teste com 3 fixtures (2 ok + 1 falha) | REA (lista de opções) + runtime |
| G-08 | Texto | **Wobble** (aspeto desenhado à mão) | **Implementado**: desvio determinístico por semente/comprimento de onda/amplitude; UI/MCP/editor; teste de reprodutibilidade | REA (parâmetros) |
| G-09 | Gravação | **Comprimento da rampa** (subida/descida de potência) | **Implementado**: `ramp_length_mm` por operação; 0 desliga; writer escala S no início/fim de cada linha de corte; UI/MCP; teste de perfil S | REA + runtime (perfil de S no G-code) |
| G-10 | Preenchimento | **Ângulo por passagem** além do cruzado | **Implementado**: ângulo, incremento e contagem de passagens por operação; cross-hatch compatível (2 passagens a 90°); UI/MCP; testes de ângulos emitidos | REA (diálogo de operação) |
| G-11 | Nós | **Barra de edição de nós** contextual | Implementado no âmbito observável: toolbar flutuante contextual em edição de nós, com as operações de nó já existentes (canto/suave/apagar, alinhar pegas, abrir/dividir, estender, simplificar, sair) e teste de regressão; sem semântica nova | craft-anything native (captura da barra) |

### P2 — decidir antes de investigar

| ID | Área | Nota |
|---|---|---|
| G-12 | *3D slice* | Funcionalidade de desenho 3D; fora do âmbito 2D de preparação. Decidir com o Nuno antes de gastar horas de REA. |
| G-13 | Código de barras | Só Code 39 por decisão registada no PLAN §33; outras simbologias exigem ordem nova. |
| G-14 | Texto variável/CSV | Excluído por decisão do PLAN §33. |
| G-15 | Altura de material, Z por passagem, laser 2, rotativo, galvo, câmara | Controlo de máquina: fora de âmbito, não se investiga. |

### O que a varredura ainda tem de responder (desconhecidos)

1. Lista completa de controlos por diálogo que a referência tem e nós não —
   sobretudo em *cut settings*, imagem, trace, offset, arrays, warp e pré-visualização.
2. Valores por omissão e limites (intervalos, tolerâncias, percentagens) de cada
   parâmetro que já existe nos dois lados mas com gama diferente.
3. Semântica do G-code produzido (ordem, S, F, ar, tabs) em desenhos de teste
   iguais nos dois programas.
4. Diferenças de importação (DXF com texto, splines, SVG com máscaras) e de
   exportação (SVG, DXF, PDF, PNG) para os mesmos fixtures.
5. Candidatos vistos no catálogo de texto mas ainda sem controlo confirmado:
   passagem direta de um objeto sem processamento, percentagem de sobreposição
   do preenchimento, ajuste fino do deslocamento do varrimento. Entram na lista
   final só depois de observados num diálogo.

---

## 3. (b) Por ferramenta: alvos, comandos e ordem

### 3.1 REA — análise do artefacto (a espinha dorsal)

O REA faz três coisas que interessam: identidade e recursos do PE, catálogo de
cadeias/símbolos, e decompilação com Ghidra. A primeira e a segunda são baratas
e correm no Pi; a terceira é pesada (ver §4).

Preparação (uma vez por sessão):

```bash
export REF_DIR="$HOME/Code/rea-work/<pasta-do-artefacto>"   # nome real só nas notas externas
export REF_EXE="$REF_DIR/<executavel>.exe"
export PATH="$HOME/tools/node-v24.22.3-linux-arm64/bin:$PATH"   # rea doctor exige >= 24.22.1
export GHIDRA_INSTALL_DIR="$HOME/tools/ghidra_12.1.4_PUBLIC"
export JAVA_HOME="/usr/lib/jvm/java-25-openjdk-arm64"
rea doctor
```

`rea doctor` está limpo quando `healthy` é `true` para o âmbito usado
(`--target "$REF_EXE" --provider ghidra`). Hopper, IDA, JADX e Kuna aparecem
como informativos e não são necessários para PE + Ghidra.

Alvos e comandos, por ordem de custo crescente:

1. **Identidade e recursos** (segundos, Pi):
   `rea inspect-pe-resources "$REF_EXE" --format json` — árvore de recursos,
   ícones, versão. Já executado: `sha256 a3fe810e…`, 23 566 248 B.
2. **Layout e importações** (segundos, Pi):
   `rea inspect-pe-imports "$REF_EXE"` e
   `rea inspect-desktop-application "$REF_DIR"` (identifica runtime e DLLs; é
   este passo que confirma Qt e que separa UI de máquina).
3. **Catálogo de texto** (minutos, Pi): as 25 traduções são o inventário de
   todos os rótulos, tooltips e diálogos. Decodificação já validada (13 656
   cadeias em pt):
   ```bash
   python3 - "$REF_DIR/…_pt.qm" <<'PY'
   import re, sys
   data = open(sys.argv[1], "rb").read()
   text = data.decode("utf-16-be", "ignore")
   runs = [r.strip() for r in re.findall(r"[^\x00-\x08\x0b-\x1f]{4,}", text)]
   open("/tmp/opencode/t38/ref-pt.txt", "w").write("\n".join(runs))
   PY
   ```
   (o caminho do `.qm` entra por variável, não fica escrito no repo)
4. **Símbolos do PDB** (minutos, Pi): importar o PDB no Ghidra antes da
   análise dá nomes de classes e métodos — é o que transforma «função
   anónima» em «diálogo de operação». Ferramentas: `llvm-pdbutil` ou `pdbparse`
   num venv, exportar mapa `endereço → símbolo` e alimentar o projeto Ghidra.
5. **Panorama e busca** (análise média, worker): `rea analyze "$REF_EXE"`,
   depois `rea search "$REF_EXE" "<literal>"` para strings e nomes de
   procedimento, `rea inspect "$REF_EXE"` para o panorama. No MCP:
   `open_binary`, `binary_overview`, `list_strings`/`search_strings`,
   `list_procedures`.
6. **Funções e fluxo** (análise pesada, worker):
   `rea function "$REF_EXE" --procedure "<símbolo>"`,
   `rea decompile "$REF_EXE" --procedure "<símbolo>"`,
   `rea xrefs "$REF_EXE" --address "<endereço|símbolo>"`,
   `rea trace "$REF_EXE" "<literal>"`.
   No MCP: `analyze_function`, `batch_decompile`, `read_function_instructions`,
   `xrefs`, `trace_feature`. Uma função por diálogo confirmado — não se
   decompila «tudo para ver».
7. **Evidência**: `rea evidence-export <bundle.json> <saida.json>` de cada lote
   para `~/Code/rea-work/<pasta>/evidencia/` (fora do repo). O resumo neutro
   entra neste repositório.

Regra de ouro: cada item G-xx fecha com (i) cadeia ou diálogo observado,
(ii) função que o trata (endereço + símbolo), (iii) comportamento descrito em
notas externas, (iv) critério de aceitação para o BeamBurin. Sem os quatro, o
item continua desconhecido.

### 3.2 craft-anything — memória, captura e comparação

Serve para três coisas que o REA não faz: manter o raciocínio (brief, plano,
hipóteses, achados, desconhecidos), capturar UI nativa e comparar o nosso
resultado com o da referência.

Fluxo por lote:

1. `core_session_show` e `core_investigation_show` — retomar o estado.
2. `core_brief_write` (pergunta, alvos, restrições, o que conta como feito).
3. `core_plan_update` (passos `todo/doing/done`).
4. `core_targets_list` — ver o que está aberto; abrir o artefacto pela ferramenta
   de abertura do servidor (o conjunto exposto depende do perfil da ligação) e
   confirmar com `core_session_show`; `list_toolsets` → `enable_toolset`
   `native` e `formats` (e `runtime` quando houver processo).
5. `list_strings`/`analyze_function` equivalentes ficam no REA; aqui registam-se
   **achados** com `core_finding_record` (exige ids de evidência) e
   **desconhecidos** com `core_unknown_add`.
6. `core_report_write` + `core_evidence_export` para
   `~/Code/rea-work/<pasta>/` — nunca para o repo.
7. `core_handoff_write` no fim de cada lote.

Uso concreto:

- **UI da referência** (worker): abrir o diálogo em causa, capturar a árvore de
  acessibilidade e o screenshot, listar controlos, medir limites. O toolset
  `native` do craft-anything é o caminho quando o servidor corre onde a app
  corre; se não correr, o fallback é UIA/AutoHotkey + capturas no worker (ver
  §4) e os ficheiros entram no craft-anything como evidência importada.
- **Formatos**: comparar exportações para o mesmo desenho (SVG, DXF, PDF, PNG)
  com o toolset `formats`; as diferenças viram critérios de aceitação.
- **Rebuild check**: depois de implementado, `rebuild_check` compara o nosso
  build com o comportamento registado, com os mesmos casos.

### 3.3 rust-anything — só quando houver código-fonte de referência

O rust-anything não lê C++ nem binários: `analyze` aceita TS/JS, Python, C, Go,
Ruby, Java e Kotlin. Portanto:

- **Não se usa** para o artefacto. Usá-lo aqui seria começar por inventar uma
  fonte que não existe.
- **Usa-se** quando um item exigir um algoritmo com implementação de referência
  numa linguagem suportada (ex.: *trace*/potrace em C, *dither* numa lib
  Python, *wobble* num motor de desenho). Nesse caso o ciclo é
  `analyze → map → bridge → record → diff → gate`, com `profile`/`bench` para
  provar que o port não perde velocidade, e `shadow` para comparação lado a
  lado. Nunca se marca um port como feito antes do `gate` (fmt, clippy -D
  warnings, testes, sem `unsafe` sem justificação).
- **Não se usa** para reescrever módulos que já são Rust nosso: o BeamBurin não
  é um port e não ganha nada com um `bridge` napi/wasm por unidade.

Critério: se a pergunta for «como é que a referência faz X?», a ferramenta é
REA/craft-anything; se for «como porto esta implementação aberta de X para
Rust?», a ferramenta é rust-anything.

---

## 4. (c) RPi4 vs worker Windows

| Trabalho | Onde | Porquê |
|---|---|---|
| Recursos, layout, importações do PE | Pi | segundos, sem provider |
| Catálogo de texto das traduções + normalização | Pi | CPU leve, resultado é texto |
| Diff catálogo ↔ `src/` do BeamBurin | Pi | `grep`/script, sem análise |
| Escrever especificação neutra e critérios | Pi | trabalho de escrita |
| Importar PDB e mapear símbolos | Pi (tentar) / worker (se doer) | `llvm-pdbutil` é leve; o Ghidra não |
| Análise Ghidra completa (23 MB, Qt, PDB) | **Worker** | 16 GB e x64; no Pi são 2,8 GB livres para um binário grande |
| `decompile-all` e dossiers de funções | **Worker** | horas de CPU; no Pi bloqueia o resto |
| UI real da referência (diálogos, limites, capturas) | **Worker** | a app é Windows; no Pi só haveria Wine, que não é prova |
| Comparar G-code/SVG/DXF exportados pela referência | **Worker** | precisa da app a correr |
| Correr o artefacto CI do BeamBurin e validar | Pi | teste, não build |

Worker: `HP-ProDesk-405-G4`, `ssh -i ~/.ssh/winbox_ed25519 Nasp@100.78.156.123`
(runbook em `~/Code/FreePlots-parity/WINDOWS-WORKER.md`). Estado em
2026-11-23: Tailscale «relay mad; offline, last seen 8h ago», `nc` para a porta
22 em timeout. **Pendente, não bloqueia**: o lote F1a/F2 corre só no Pi; quando
o worker voltar, F1b/F3 arrancam sem repetir o que já está feito.

Boas práticas no worker:

- Copiar o artefacto para `C:\work\ref\` com hash verificado; nada de analisar
  a partir de unidade de rede.
- Análise Ghidra uma vez, exportar o projeto e copiar de volta para o Pi: as
  consultas seguintes (`open_binary` sobre a base de análise) são baratas e não
  repetem o trabalho.
- Registar sempre a versão usada; um artefacto novo invalida os endereços.

---

## 5. Ordem de execução

| Lote | Onde | Duração | Entregável |
|---|---|---|---|
| **F0** Congelar o alvo | Pi | 30 min | Hash do executável e do PDB, `REF_DIR` nas notas externas, `rea doctor` limpo, catálogo de texto das traduções em `/tmp` |
| **F1a** Inventário estático leve | Pi | 1–2 h | Tabela diálogo → cadeias → controlos prováveis; lista de funções candidatas por nome (PDB) |
| **F1b** Análise profunda | Worker | 2–4 h | Projeto Ghidra + PDB, panorama, `list_procedures` filtrado por classes de diálogo, dossiers das funções dos itens P0 |
| **F2** Diff e prioridades | Pi | 1–2 h | Lista final G-xx com estado, evidência e critério de aceitação; notas externas atualizadas |
| **F3** Observação de runtime | Worker | 2–3 h | Capturas e medições dos itens P0/P1 (sobrecorte, perfuração, potência min/máx, ordem, biblioteca, trace múltiplo) |
| **F4** Especificação | Pi | 1 h por item | Comportamento esperado, limites, erros, testes previstos — em notas externas |
| **F5** Implementação | Pi (código) + CI | por lote de 3–5 itens | Código só com ordem nova do Nuno, testes em CI, sem build local |
| **F6** Verificação | Pi | por lote | Artefacto CI a correr no Pi, comparado com a especificação |

Porta de saída de cada lote: lista de itens fechados com evidência, itens que
passaram a desconhecidos e o próximo lote escrito. Nada avança «porque parece
igual».

---

## 6. Critérios de conclusão desta investigação

1. Cada item G-xx tem estado explícito: **em falta**, **parcial**, **igual** ou
   **fora de âmbito**, com a evidência que o sustenta.
2. Cada item em falta tem especificação neutra (comportamento, parâmetros,
   limites, erros) e um critério de aceitação testável em CI.
3. As notas externas têm o catálogo completo e os bundles de evidência; o
   repositório tem apenas este plano e, mais tarde, o resumo neutro.
4. Nenhum ficheiro do repositório nomeia o produto, nenhum código foi escrito
   sem ordem, `target/` não existe no fim de cada lote.

## 7. Riscos e mitigação

| Risco | Mitigação |
|---|---|
| Ghidra no Pi sem memória | análise completa só no worker; projeto copiado para o Pi para consultas |
| PDB sem símbolos privados | cair para cadeias + RTTI/Qt metaobject; registar como desconhecido, não inventar |
| Worker desligado | F0–F2 correm no Pi; F1b/F3 ficam pendentes com o comando pronto |
| Versão do artefacto diferente da esperada | confirmar no About em runtime e congelar hash antes de comparar |
| Contaminação clean room | só comportamento observado; nada de código, texto, ícone ou layout copiado; nome do produto fora do repo |
| Deriva de prioridades | P0 primeiro; P2 só com decisão do Nuno |

---

## 8. Resultados F1a (2026-11-23)

Inventário estático feito no Pi com os parsers de PE do REA, as cadeias do
executável e os nomes do PDB; as notas completas ficam fora do repositório.

Números medidos:

- **Importações**: 55 DLLs, 4 114 funções; runtime **Qt 6** (Widgets 1 772,
  Core 1 128, Gui 480, Xml 31, PrintSupport 8); rede/áudio (Network,
  Multimedia); máquina (SerialPort, libusb, SETUPAPI); `potrace` para
  vetorização. Isto separa o que é UI do que é controlo de máquina.
- **Símbolos**: 57 056 nomes decorados, **1 121 classes** (637 com ≥4
  métodos); 42 classes com slots de controlo → **350 controlos**; a janela
  principal tem **193 ações** e 224 controlos.
- **Diálogo de operação** (12 controlos): modo, modo de imagem, *dot mode*,
  perfuração, *pass-through*, *flood fill*, cut-through no início e no fim,
  botão de sub-camada, predefinições.
- **Outros diálogos**: otimização de corte (4), teste de material (7),
  biblioteca de artes (5), biblioteca de cortes (6), definições (4), ajustar
  imagem (4).
- **Etiquetas**: 4 641 cadeias pt → 2 906 curtas → 1 661 sem correspondência
  lexical. O método por palavras é ruidoso e **não é conclusivo**; a cobertura
  prova-se pelo inventário de ações e controlos, não pelo diff de etiquetas.
- `rea search` obriga ao import Ghidra (não terminou em 120 s no Pi): fica
  para F1b, como planeado.

### Candidatos novos (não estavam nas tabelas de §2)

| ID | Item | Estado no BeamBurin |
|---|---|---|
| G-16 | Sub-camadas por entrada de corte | ausente |
| G-17 | Cut-through no início e no fim | **implementado (assunção F3)** |
| G-18 | *Flood fill* | **implementado (assunção F3)** |
| G-19 | *Crop* de imagem como caminho (aplicar, remover, achatar) | **implementado no âmbito observável**: crop retangular existente + crop por caminho (aplicar/remover/achatar) com undo; exclusão por caminho no raster; testes de pixels e undo |
| G-20 | Converter em bitmap, caminho ou corte | **implementado no âmbito observável**: converter em caminho já existia; converter seleção em bitmap (rasteriza para PNG/imagem) e converter para corte (modo OutlineCutting na operação/camada) adicionados com UI/MCP/testes |
| G-21 | Cortes por último na ordem do trabalho | **implementado no âmbito observável**: opção `cuts_last` em JobOptions/UI/MCP/preset reordena OutlineCutting após gravação/fill mantendo ordem relativa; teste de sequência job engrave+cut |
| G-22 | Espelhar sobre uma linha | ausente (só flip H/V) |
| G-23 | Mover para as oito âncoras da página | **implementado no âmbito observável**: 8 âncoras (cantos/lados) com margem; núcleo+MCP+testes de coordenadas |
| G-24 | Eliminar formas duplicadas na UI | **implementado no âmbito observável**: relatório de duplicadas com pré-visualização e ação “Remove duplicates” (chama remoção existente) com undo; teste de UI |
| G-25 | *Fillet* de cantos | **implementado no âmbito observável**: fillet de todos os cantos em retângulos/polilinhas (inclui internos) com raio; raio maior que lado rejeitado; MCP+testes geométricos |
| G-26 | Editar e achatar array paramétrico | **implementado no âmbito observável**: editar parâmetros (update/edit_array) e achatar para formas individuais (flatten_array) com UI/MCP; teste cobre edição e flatten com contagem |
| G-27 | *Pass-through* de imagem | **fechado por formato** (nota manual/tooltip, sem comportamento novo) |
| G-28 | *Dot mode* vetorial, distinto da perfuração | **implementado no âmbito observável** — dot mode imagem com espaçamento/tamanho, potência por nível em cinzentos, UI/MCP/preset, teste conta pontos e regressão desligado |
| G-29 | *Bundles* de configuração (preferências + bibliotecas) | **implementado no âmbito observável** | Pacote versionado com preferências e bibliotecas (perfis, biblioteca de arte, máquinas), validação completa, round-trip guardar/carregar e ficheiro corrompido rejeitado com erro legível; UI (Importar/Exportar bundle) e MCP (`export_config_bundle`/`import_config_bundle`); teste cobre round-trip e corrompido |
| G-30 | Destacar formas da camada (*flash*) | **implementado no âmbito observável**: checkbox «Flash layer» no painel de camadas liga um contorno temporário das formas visíveis da camada ativa; passada de desenho só sobrepõe a cena, sem tocar no documento nem na história; teste de estado cobre ligar/desligar, filtro de camada/objetos ocultos e ausência de mutação |
| G-31 | Mover a seleção em conjunto (H/V) | **implementado no âmbito observável**: `move_selection_together` desloca todas as formas móveis selecionadas no mesmo eixo e distância, preservando as distâncias relativas; um passo de undo; MCP `move_selection_together`; testes de coordenadas em H/V, de distâncias relativas e de recusa sem mutação |

Prioridade para F2: os P0 de §2 (G-01 a G-04) mais **G-17, G-18** e
**G-27**, que mudam o resultado do corte e da imagem; G-25 a G-31 são
funcionalidade visível, não correção.

Próximo: **F1b** (worker) com o import Ghidra + PDB e o `rea search` dos
literais; o worker continua offline.

---

## 9. Resultados F2 (2026-11-24): registo consolidado

O estado de cada item foi medido por leitura de `src/` (sem build, sem testes
locais) e cruzado com a evidência do artefacto. Escala usada:

- **presente** — existe e é alcançável pela UI, CLI ou MCP;
- **parcial** — existe no núcleo mas não está exposto, ou é mais estreito;
- **ausente** — nenhum caminho de código.

Os valores por omissão e as fórmulas da referência só se fixam na observação
de runtime (F3); até lá ficam como desconhecidos e não se inventam.

### Correções ao §8

| ID | §8 dizia | Estado medido |
|---|---|---|
| G-22 | ausente | **presente** — espelhar sobre uma linha existe, com menu e testes |
| G-26 | ausente | **presente/confirmado** — editar e achatar array existem com UI/MCP; teste G-26 cobre edição+flatten+contagem |
| G-19 | ausente | **implementado no âmbito observável** — crop retangular e crop por caminho (aplicar, remover, achatar) com undo; teste de pixels |
| G-20 | ausente | **parcial** — converter em caminho existe; faltam bitmap e corte |
| G-02 | ausente | **implementado no âmbito observável** — `power` é o máximo e `min_power` opcional forma a gama; verificação de S em [mín, máx] |
| G-04 | parcial | **parcial/implementado no âmbito observável** — opções de trabalho expostas; remoção de sobreposições por operação/potência; prioridade por objeto/«por direção» adiada à observação runtime |
| G-24 | parcial | **parcial** — remoção existe no núcleo e no MCP; a UI só relata |
| G-11 | ausente | **implementado no âmbito observável** — toolbar contextual de edição de nós expõe as operações de nó já existentes (sem semântica nova), com teste de regressão |

G-22 e G-26 saem da lista de trabalho; G-11 passa a lacuna de apresentação.

### P0 — corte e controlo de qualidade

| ID | Item | Estado | Critério de aceitação |
|---|---|---|---|
| G-01 | Sobrecorte em contornos fechados | implementado (mm ou %) | Com sobrecorte S>0, a última passagem excede o fecho em S mm ou S% do perímetro; S=0 reproduz o G-code atual; negativo é rejeitado; teste mede comprimento e coordenadas |
| G-02 | Potência mínima e máxima | **implementado no âmbito observável** | O job nunca escreve S fora de [mín, máx]; mínimo > máximo é rejeitado; omissão igual à potência atual; projeto antigo abre com mín = máx; teste verifica S e validação |
| G-03 | Modo de perfuração | **implementado no âmbito observável** | Ligado, alterna corte e deslocamento segundo comprimento e intervalo; desligado, G-code idêntico; teste conta segmentos e mede cada traço |
| G-16 | Sub-camadas por entrada de corte | **implementado** | Cada entrada pode ter sub-camadas independentes (cópia dos parâmetros); duplicar/remover; remover todas volta ao comportamento de camada única; ordem preservada no job e no G-code; round-trip, ordem, desativada ignorada, regressão sem sub-camadas |
| G-17 | Cut-through no início e no fim | **implementado (assunção F3)** | Valor > 0 acrescenta esse comprimento em cada extremidade; 0 desliga; sem observação F3, assume-se extensão reta independente de lead-in/out e documenta-se; teste mede o extra e regressão com 0 |
| G-04 | Prioridade por objeto e otimização | **implementado no âmbito observável** | Opções de trabalho expostas (velocidade de deslocação, ordenação assistida, deslocar para a origem, origem, remover sobreposições) em UI/MCP/preset; remoção de sobreposições corta cada troço colinear coberto uma só vez por operação/potência; prioridade por objeto e «por direção» ficam para a observação de runtime (documentado, sem semântica inventada); testes comparam comprimentos e sequência |
| G-18 | *Flood fill* | **implementado (assunção F3)** | Opção por operação: preenche a união das áreas limitadas pelos contornos fechados da operação; ilhas/furos ficam vazios; contornos abertos ignorados com aviso; limite 64 contornos por operação; `FillWithOutline` mantém contorno por objeto; desligado mantém preenchimento por objeto; testes de área/união e de intersecção com ilha |
| G-27 | *Pass-through* de imagem | **fechado por formato** | Diferença de formato documentada: gravação em cinzentos com potência variável é o equivalente em G-code. Nota no manual/help (`src/ui/help.rs`, tópico `image_adjust`) e tooltip na UI de operações (`src/app/dialogs_operations.rs`); teste de guarda em `src/ui/help.rs` e `src/app/tests.rs`. |
| G-28 | *Dot mode* vetorial | **implementado no âmbito observável** | Opção de imagem com dot mode, espaçamento (omissão 0,5 mm) e tamanho do ponto (omissão 0,2 mm); pontos só onde a preparação queima; potência por nível em cinzentos; desligado reproduz raster atual; UI/MCP (`set_image_dot_mode`); teste conta pontos e verifica desligado inalterado |

### P1 — funcionalidade visível

| ID | Item | Estado | Critério de aceitação |
|---|---|---|---|
| G-05 | Biblioteca de artes | **implementado** | Ficheiro próprio de formas (`art_library.json`, versão/validação atómica); adicionar seleção, arrastar/colocar no projeto, renomear e apagar; ficheiro inválido não corrompe; round-trip testado |
| G-06 | Copiar ao longo de um caminho | **implementado** | N cópias ao longo de caminho aberto ou fechado, com orientação tangente opcional e deslocamento/início; teste de contagem e posições |
| G-07 | Trace de vários ficheiros | **implementado** | Mesmas opções em vários ficheiros, um objeto por imagem, falhas por ficheiro; teste com três fixtures |
| G-08 | *Wobble* | **implementado** | Desvio determinístico (mesma semente, mesmo resultado) com comprimento de onda e amplitude; UI/MCP/editor; teste de reprodutibilidade |
| G-09 | Rampa de potência | **implementado** | Comprimento de rampa sobe e desce S no início e fim de cada linha; 0 desliga; writer/UI/MCP; teste do perfil de S |
| G-10 | Ângulo por passagem | **implementado** | Ângulo por passagem com incremento e contagem; cruzado = duas passagens a 90° (compat); teste dos ângulos emitidos |
| G-19 | *Crop* de imagem por caminho | **implementado no âmbito observável** | Caminho fechado recorta a imagem (crop por caminho), com aplicar, remover, achatar e undo; teste de pixels/regressão |
| G-20 | Converter em bitmap, caminho ou corte | **implementado no âmbito observável** | Caminho já existia; seleção rasterizada para bitmap (PNG, DPI configurável) e conversão para corte (operação/camada para OutlineCutting) com undo; testes |
| G-21 | Cortes por último | **implementado no âmbito observável** | Opção `cuts_last` coloca operações OutlineCutting depois das de gravação/fill na ordem de execução; UI/MCP/preset; teste de sequência |
| G-23 | Mover para as oito âncoras da página | **implementado no âmbito observável** | Mover seleção para 8 âncoras da página com margem; MCP; testes de coordenadas nos cantos e lados |
| G-24 | Eliminar duplicadas na UI | **implementado no âmbito observável** | Relatório Find duplicates com pré-visualização e botão Remove duplicates que chama remoção existente; undo; teste de UI |
| G-25 | *Fillet* de cantos | **implementado no âmbito observável** | Arredondar cantos com raio, incluindo internos; raio maior que o lado é rejeitado; MCP+testes geométricos |
| G-29 | *Bundles* de configuração | ausente | Pacote com preferências e bibliotecas, com versão e validação; round-trip e ficheiro corrompido testados |
| G-30 | Destacar formas da camada | **implementado no âmbito observável** | Destaque temporário das formas visíveis da camada ativa pela checkbox do painel de camadas; nunca altera o documento, a história ou a gravação; teste de estado cobre ligar/desligar, sem mutação, e teste de desenho cobre só a camada ativa |
| G-31 | Mover a seleção em conjunto | **implementado no âmbito observável** | Mover em H ou V por distância com sinal, com o mesmo deslocamento em todos os objetos móveis; distâncias relativas inalteradas; um passo de undo; MCP; testes de coordenadas nos dois eixos e de recusa (vazio/zero/não finito/bloqueado) sem mutação |

### Ordem de implementação (F5)

1. **Lote A — corte**: D-01, G-01, G-02, G-03, G-16, G-17 (mesmo modelo de
   parâmetros e mesmo emissor de G-code). G-17 implementado com assunção F3
   documentada (sem observação runtime).
2. **Lote B — ordem e imagem**: G-04, G-18, G-27, G-28 (G-27 fechado por formato; G-28 implementado).
3. **Lote C — desenho**: G-05, G-06, G-07, G-09, G-10.
4. **Lote D — objetos**: G-19, G-20, G-21, G-23, G-25.
5. **Lote E — acabamento**: G-11, G-24, G-29, G-30, G-31 (implementado).

Cada lote entrega lógica, UI, persistência, erros e testes, e atualiza o
`PLAN.md` §33 no mesmo commit.

### Desconhecidos que a observação de runtime tem de fechar

Sobrecorte (percentagem sobre o quê), âmbito do mínimo de potência, unidades e
alcance da perfuração, herança das sub-camadas, âmbito do cut-through,
granularidade da prioridade, parâmetros do *flood fill*, o que o
*pass-through* ignora, espaçamento do *dot mode*, efeito destrutivo de achatar
o crop e formato do pacote de configuração.

---

## 10. Especificação do lote A (2026-11-24)

Comportamento esperado de G-01, G-02, G-03 e G-16, com limites, erros e testes
previstos. As notas completas ficam fora do repositório; aqui fica o que muda
decisões do plano.

### Pré-requisito D-01 — caminho aberto não se fecha

O emissor fecha **todo** o contorno: se o último ponto difere do primeiro,
acrescenta o primeiro, sem consultar se o caminho está fechado. O indicador
existe no modelo (`Path::is_closed`) e perde-se na passagem para o emissor.
Efeito: uma linha ou um traço de lápis ganha um segmento de fecho que não foi
desenhado. Correção: levar o indicador até ao emissor, fechar só o que é
fechado e deixar de aplicar tabs a caminhos abertos (com aviso no relatório).
É pré-requisito do sobrecorte, que só existe em contornos fechados, e corrige
uma diferença real de G-code.

**Implementado.** O indicador é agora levado de `Shape::to_path`/
`text_to_paths` até `append_contour`: só um contorno fechado recebe o segmento
de fecho; um caminho aberto é cortado tal como foi desenhado e os tabs são
ignorados com aviso no relatório. Testes: `an_open_polyline_is_cut_as_drawn`,
`a_closed_rectangle_still_returns_to_its_start`, `text_outlines_stay_closed`,
`tabs_are_not_applied_to_an_open_path`, `a_closed_contour_keeps_its_tabs`.

### Decisões por item

| Item | Decisão | Teste que fecha |
|---|---|---|
| G-01 | Campo `overcut` com unidade mm ou percentagem (0–50 mm, 0–100%); só contornos fechados; emitido **uma vez**, depois do ciclo de passagens, no sentido do percurso; percentagem sobre o perímetro depois do kerf; cauda para no início de um vão de tab; 0 reproduz o G-code atual | comprimento extra de 2 mm num quadrado de 10 mm; 10% de 40 mm = 4 mm; uma só cauda com 3 passagens; regressão byte a byte com 0 |
| G-02 | Mínimo opcional: `None` = sem mínimo (comportamento atual); `Some(v)` exige `0 < v <= máximo`; a imagem em cinzentos mapeia o nível para `[mín, máx]` em vez de `[0, máx]`, eliminando o nível 0 a S0; comentário mostra o intervalo | S nunca abaixo do mínimo; projeto sem o campo corta como hoje; mínimo > máximo recusado |
| G-03 | `perforation` + comprimento e intervalo (omissão 1/1 mm); traços ancorados no início do contorno; aplica-se a caminhos fechados e abertos; tabs têm precedência e o padrão continua a contar o comprimento; padrão maior que o perímetro vira um traço único com aviso | 10 mm com 1/1 → 5 traços e 5 mm cortados; desligado = G-code atual; comprimento ou intervalo a 0 recusado |
| G-16 | Sub-camada é **cópia independente** do principal (sem herança por campo, até F3 provar o contrário); mesmo modo do principal; emitida depois do principal e antes da operação seguinte; remover todas volta ao comportamento atual | ordem de emissão; sub-camada desativada ignorada; editar o principal não altera a cópia; round-trip; regressão sem sub-camadas |
| G-17 | **Implementado com assunção F3.** Sem observação de runtime, assume-se: `cut_through_start_mm`/`cut_through_end_mm` adicionam extensão reta na extremidade inicial/final, independentes de lead-in/lead-out; 0 desliga e reproduz comportamento atual. Reavaliar semântica quando houver G-code observado. | extra medido em G-code; 0 byte-igual ao anterior; validação 0-50 mm; round-trip/serde default |

### Impacto na ordem de implementação

**G-01 implementado.** `OperationParams` ganhou `overcut` e `overcut_unit`
(mm ou %), ambos com `#[serde(default)]` e zero por omissão; a cauda é calculada
em `append_contour` sobre o perímetro já com kerf, guardada em
`Toolpath::overcut` e emitida uma só vez depois do ciclo de passagens. Testes:
`a_two_millimetre_overcut_extends_a_ten_millimetre_square`,
`ten_percent_of_a_forty_millimetre_perimeter_is_four_millimetres`,
`a_percentage_overcut_uses_the_kerfed_perimeter`,
`the_overcut_is_emitted_once_with_three_passes`,
`the_overcut_tail_stops_at_the_first_tab_gap`,
`an_open_path_has_no_overcut`,
`a_zero_overcut_keeps_the_job_byte_for_byte`.
O teste do quadrado de 10 mm mede a cauda a partir do ponto de fecho (0 mm)
até ao ponto final (2 mm), além de verificar o comprimento total; a UI expõe o
valor e o seletor de unidade, com guarda em `src/app/tests.rs`.

**G-02 implementado.** `OperationParams.min_power: Option<f64>` (omissão
`None`) define o piso da gama em percentagem; o raster em cinzentos mapeia o
nível l para `min + (max-min)*l/16` e o comentário do job mostra `Smin-Smax`.
Testes de validação/modelo e de job (`grayscale_with_minimum_power_never_writes_s_below_it`,
`a_project_without_the_min_power_field_keeps_the_gcode_unchanged`).

**G-03 implementado.** `OperationParams.perforation`,
`perforation_length_mm` e `perforation_gap_mm` (omissão `false, 1.0, 1.0`).
Vãos de perfuração são fundidos com vãos de tab (tab prevalece); padrão maior
que o contorno cai para um traço único com aviso. Testes
(`perforation_breaks_a_closed_contour_into_strokes_and_gaps`,
`perforation_applies_to_an_open_path`,
`tabs_win_over_perforation_gaps`,
`a_pattern_longer_than_the_contour_falls_back_to_one_stroke`,
`turning_perforation_off_keeps_the_gcode_unchanged`).

**G-16 implementado.** `Operation.sub_layers: Vec<SubLayer>` com
`#[serde(default)]` (vazio nos projetos existentes). `SubLayer { id, name,
params, enabled }` é cópia independente dos parâmetros do principal; `op_type`
fica na operação. Emissão: principal e depois cada sub-camada ativa, pela
ordem, antes da operação seguinte; comentário `Operação N: <nome> sub-layer k -
<objeto>`. UI: secção «Sub-layers» com adicionar, duplicar, mover, remover e
edição de campos básicos. MCP: `create_operation.sub_layers[]`. Testes:
`sub_layers_round_trip_through_json`,
`an_operation_without_sub_layers_defaults_to_empty`,
`sub_layer_validation_rejects_bad_params_and_duplicate_ids`,
`sub_layers_are_emitted_in_order_after_the_parent`,
`a_disabled_sub_layer_is_skipped`,
`a_sub_layer_is_an_independent_copy_of_the_parent`,
`removing_every_sub_layer_restores_the_current_output`,
`an_operation_without_sub_layers_keeps_the_current_gcode`.

**G-17 implementado (assunção F3).** `OperationParams.cut_through_start_mm` e
`cut_through_end_mm` (0-50 mm, `#[serde(default)]` zero). Sem observação de
runtime, assume-se extensão reta independente de lead-in/lead-out: início
adiciona distância extra ao longo de -forward antes do contorno; fim adiciona
extensão ao longo de +forward no último ponto (após lead-out, com travel de
retorno quando lead-out afasta). Reavaliar com G-code observado. Testes:
`cut_through_defaults_and_validates`,
`cut_through_adds_extra_length_at_both_extremities`,
`cut_through_zero_keeps_gcode_unchanged`.

O lote A passa a ser **D-01, G-01, G-02, G-03, G-16, G-17** (G-17 com assunção
F3 documentada). Cada parâmetro novo usa `#[serde(default)]` com omissão que
reproduz o G-code atual, entra no diálogo de operação, no modelo, no emissor,
no esquema do MCP e no `PLAN.md` §33, com um teste de regressão por parâmetro
desligado.

**G-02 implementado.** `OperationParams` ganhou `min_power: Option<f64>` com
`#[serde(default)]` (`None` = sem mínimo), validado como `0 < min <= power`;
`Resolved` e `Toolpath` levam o mínimo em S. Na gravação em cinzentos o nível
`l` passa a mapear para `min + (max - min) * l / 16`, pelo que o nível 0 queima
no mínimo em vez de S0; fora da gravação o corte continua no máximo. O
comentário mostra `Smin-Smax` e o diálogo ganhou «Min power (%)» com a casinha
«Power range». Testes: `grayscale_never_goes_below_the_minimum_power`,
`grayscale_without_a_minimum_keeps_the_current_output`,
`a_minimum_power_leaves_vector_cuts_at_the_maximum`,
`minimum_above_maximum_is_rejected`,
`a_project_without_the_field_opens_and_cuts_as_before`.
O teste de gravação em cinzentos verifica o teto e o piso: todos os S emitidos
(exceto S0 de laser desligado) ficam em [50, 200] e ambos os extremos aparecem;
a UI expõe «Max power (%)» e «Min power (%)» com a casinha «Power range», com
guarda em `src/app/tests.rs`.

**G-03 implementado.** `OperationParams` ganhou `perforation: bool` (omissão
`false`) e `perforation_length_mm`/`perforation_gap_mm` (omissão 1 mm), todos
com `#[serde(default)]`; com `perforation` ligado ambos têm de ficar em
`0 < v <= 100`. O emissor divide cada contorno em traços ancorados no início
(corta primeiro), juntando os vãos de perfuração aos vãos de tab — o tab
prevalece, porque as sobreposições são fundidas antes de emitir. Aplica-se a
contornos fechados e abertos e repete-se em todas as passagens. Um padrão maior
que o contorno cai para um único traço do perímetro, com aviso no relatório.
Desligado, o G-code fica byte a byte igual. Testes:
`perforation_alternates_cut_and_travel`,
`perforation_pattern_starts_at_the_start_point`,
`perforation_applies_to_a_closed_contour`,
`tabs_win_over_perforation_gaps`,
`a_pattern_longer_than_the_contour_cuts_it_once`,
`perforation_off_keeps_the_current_gcode`,
`perforation_requires_positive_length_and_gap`.
O teste de alternância conta os cinco traços de uma linha de 10 mm a 1/1 e
mede cada um (1 mm), além do total cortado (5 mm); a UI expõe o interruptor e
ambos os campos, com guarda em `src/app/tests.rs`.

---

## 11. Especificação do lote B (2026-11-24)

Comportamento esperado de G-04, G-18, G-27 e G-28; notas completas fora do
repositório. Duas conclusões mudam o lote: G-04 divide-se e G-27 não tem
equivalente no nosso formato de saída.

### G-04 — dividido

- **G-04a, implementável**: expor as opções de trabalho que já existem no
  motor mas não na UI — velocidade de deslocação, ordenação assistida,
  deslocar para a origem — a par da origem do trabalho; guardar com o projeto e
  nos presets de exportação; preset antigo abre com as omissões atuais.
- **G-04b, implementável**: remover sobreposições, opção de trabalho desligada
  por omissão. Dentro de cada operação e por potência, cada troço coberto por
  outro colinear é cortado uma só vez: segmentos divididos nos cruzamentos,
  intervalo emitido na primeira ocorrência; nunca entre operações, potências
  diferentes, deslocações ou vãos de tab. Idempotente; o relatório mostra os
  milímetros poupados. Desligada, G-code atual.
- **G-04c, adiado**: prioridade por objeto e ordenação «por direção». A
  evidência não diz se a prioridade é por camada ou por objeto nem o que «por
  direção» ordena; a ordem do painel já é a prioridade por camada. Sem G-code
  observado, não se acrescenta semântica inventada.

### G-18 — preenchimento de região (implementado, assunção F3)

Ligado, o preenchimento passa a ser feito sobre a **união das áreas limitadas
pelos contornos fechados da operação**, e não objeto a objeto: contornos
encostados enchem uma só vez, furos ficam vazios. A área livre é calculada por
amostragem dos intervalos de varrimento contra sólidos e furos da operação;
ângulo, intervalo, margem, deslocamento, alternância, overscan e cross-hatch
vêm da operação. Caminhos abertos são ignorados com aviso. Determinístico (sem
clique): enche toda a área limitada pela operação. Limite de 64 contornos por
operação, acima do qual a validação recusa. `FillWithOutline` mantém o contorno
por objeto. Desligado, comportamento anterior por objeto.

### G-27 — fechado como diferença de formato

*Pass-through* significa enviar a imagem sem preparação para o controlador a
interpretar. O BeamBurin entrega G-code, onde não existe esse canal; o
equivalente observável é a gravação em cinzentos com potência variável, que já
existe. Nada a implementar no emissor: fica só a nota no manual e no tooltip.
Se um dia houver exportação raster para controlador, o item volta.

### G-28 — modo de pontos

Opção de imagem com espaçamento (omissão 0,5 mm) e tamanho do ponto (omissão
0,2 mm); cada ponto é um corte curto do tamanho indicado — o escritor não tem
pausa, e um segmento é a forma honesta de marcar um ponto. A preparação
continua a decidir que pixels queimam; em cinzentos cada ponto leva o nível do
pixel. Desligado reproduz o raster atual. Distinto da perfuração (contornos) e
compatível com ela. Espaçamento ou tamanho a zero é recusado; tamanho maior que
o espaçamento avisa sem impedir; os pontos contam para o limite de movimentos
do raster.

### Lote B final

**G-04a, G-04b, G-18, G-28.** Adiado para F3: G-04c. Fechado por formato:
G-27. Cada opção nova é guardada com o projeto e nos presets, e cada item traz
um teste de regressão com a opção desligada.
