# Investigação REA — F1b (parcial, evidência neutra)

Data: 2026-11-28. Execução no worker Windows dedicado, via REA CLI 6.7.0 com
provider Ghidra 12.1.4 e JDK 21. Artefacto de referência PE x86_64 (23 566 248 B), com ficheiro de símbolos
PDB lado a lado (17 715 200 B); hashes verificados fora do repo. Os caminhos reais e identificadores do artefacto ficam nas notas
externas; este registo é neutro.

## Estado

**Parcial.** A importação/análise Ghidra inicial atingiu o prazo de arranque por
defeito do REA e não produziu evidência utilizável. Uma segunda execução com
prazo de arranque alargado (`REA_GHIDRA_STARTUP_TIMEOUT_MS=1800000`) concluiu e
gerou snapshot/análise. Pesquisas complementares foram retomadas sobre o
snapshot existente; vários lotes de pesquisa/xref excederam o tempo disponível
ou falharam com erro de bridge Ghidra, pelo que a cobertura P0 ficou incompleta.
Os processos REA/Ghidra no worker foram terminados após recolha.

## Observações do panorama (análise)

- Formato: PE, arquitetura x86_64.
- Segmentos: `.text`, `.rdata`, `.data`, `.pdata`, `.rsrc`, `.reloc`, `Headers`,
  `tdb`.
- Inventário Ghidra: 26 009 procedimentos, 28 128 strings definidas.
- Limitações relevantes reportadas pelo REA: importação efémera; strings apenas
  definidas pelo Ghidra (ausência não prova inexistência no artefacto); o Ghidra
  referenciou um PDB com estado de carregamento desconhecido e o REA não admite
  PDB externo seleccionado pelo chamador; análise apenas após auto-análise
  completa; anotações efémeras.

## Pesquisas P0 (literal, case-insensitive, cobertura parcial)

| Termo | Strings | Procedimentos (nome) | Xrefs obtidas | Estado |
|---|---:|---:|---|---|
| `overcut` | 6 | 0 | 3 endereços de código (2 para token de propriedade; 1 para rótulo mm; 1 para rótulo %) | Parcial |
| `perforat` / perfuração | 8 | 0 | não concluído | Parcial |
| `sublayer` / `sub-layer` | evidência anterior indicava 18; reexecução não concluiu | não concluído | não concluído | Inconclusivo (reexecução falhou/timeout) |
| `cut through` / `cutthrough` | 13 (`cutthrough`) | não concluído | não concluído | Parcial |
| `min power` | 7 | não concluído | não concluído | Parcial |
| `max power` | falha de consulta (erro bridge/análise) | 0 no lote concluído | não concluído | Inconclusivo (falha de consulta) |
| `flood fill` | 3 | não concluído | não concluído | Parcial |
| `pass-through` / `passthrough` | não concluído | 0 no lote concluído | não concluído | Inconclusivo (timeout/falha) |
| `priority` | 33 | 2 externos (símbolos de framework, não domínio) | não concluído | Parcial |

Notas:
- Contagens referem-se a resultados normalizados devolvidos pelo REA no momento
  da recolha; ausência não prova inexistência.
- Nomes de procedimento podem não preservar literais de UI; ausência no nome não
  implica ausência de implementação.
- Xrefs obtidas são endereços de referência em código; funções contentoras e
  descompilação mínima não foram concluídas nesta passagem por limites de tempo/
  falhas de bridge.

## Observações neutras por termo (sem literais de UI)

- **Overcut**: strings incluem token interno, identificadores de controlo e
  rótulos com unidades mm/%; xrefs indicam uso em código (candidatos a lógica de
  ajuste de trajectória/parametrização).
- **Perfuração**: strings incluem token interno, callback de UI e descrição de
  alternância corte/salto com parâmetros de comprimento.
- **Subcamadas**: evidência anterior indicou conjunto de strings relacionadas com
  gestão de subcamadas; reexecução não produziu ficheiro válido nesta passagem.
- **Cut-through**: strings cobrem variantes start/end e callbacks/identificadores
  de controlo; sem resolução de função contentora.
- **Potência min/máx**: min power tem strings de propriedade/UI e aviso de
  configuração; max power não teve resultado válido por falha de consulta.
- **Flood fill**: poucas strings relacionadas com preenchimento/rasterização.
- **Pass-through**: pesquisa inconclusiva nesta passagem.
- **Prioridade**: muitas strings relacionadas com ordem/prioridade de corte e
  acções de UI; matches por nome de procedimento foram externos a frameworks.

## Lacunas e próximos passos F1b

1. Repetir apenas termos inconclusivos (`max power`, `pass-through/passthrough`,
   `sub-layer/sublayer`, xrefs pendentes) sobre snapshot válido, um termo por
   vez, com captura de erro isolada.
2. Resolver xrefs para função contentora e obter descompilação mínima/pseudocódigo
   apenas nas 2-3 funções mais relevantes por termo P0 com evidência.
3. Avaliar caminho/suporte de PDB suportado pelo REA antes de nova importação
   pesada; não copiar PDB para o repo.
4. Promover a registo final F1b quando houver funções/xrefs suficientes, com
   factos neutros (papéis, parâmetros observados, fluxo de dados).

## Artefactos externos

- Raw REA JSON e snapshots mantidos em área de trabalho externa (fora do repo),
  por conterem identificadores do artefacto; não copiar para o repo.
- Notas externas F1a/F2 mantidas fora do repo pelo mesmo motivo.
