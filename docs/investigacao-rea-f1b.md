# Investigação REA — F1b (parcial, evidência neutra)

Data: 2026-11-28. Execução no worker Windows dedicado, via REA CLI 6.7.0 com
provider Ghidra 12.1.4 e JDK 21. Artefacto de referência PE x86_64 (23 566 248 B), com ficheiro de símbolos
PDB lado a lado (17 715 200 B); hashes verificados fora do repo. Os caminhos reais e identificadores do artefacto ficam nas notas
externas; este registo é neutro.

## Estado

**Parcial.** A importação/análise Ghidra inicial atingiu o prazo de arranque por
defeito do REA e não produziu evidência utilizável. Uma segunda execução com
prazo de arranque alargado (`REA_GHIDRA_STARTUP_TIMEOUT_MS=1800000`) concluiu e
gerou snapshot/análise. As pesquisas de strings/procedimentos e xrefs foram
executadas em lotes sobre esse snapshot; alguns lotes excederam o tempo
disponível e foram interrompidos, pelo que a cobertura é incompleta. Os
processos REA/Ghidra no worker foram terminados após recolha.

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

## Pesquisas de strings (literal, case-insensitive, cobertura parcial)

| Termo | Resultado observado | Notas |
|---|---:|---|
| `overcut` | 6 strings | inclui tokens de propriedade/UI e rótulos com unidade mm/% |
| `perforat` | 8 strings | inclui modo/perforação, callback de UI e descrição de alternância corte/salto |
| `sublayer` | 18 strings | inclui SubLayer/SubLayers, botões add/remove/clone, nome e estado |
| `sub-layer` | 0 no lote concluído | lote seguinte vazio/interrompido; inconclusivo |
| `cut through` | 0 no lote concluído | inconclusivo por cobertura parcial |
| `min power` / `max power` | não concluído | lote interrompido |
| `flood fill` / `pass-through` / `priority` | não concluído | lote interrompido |

Os valores literais das strings e endereços foram capturados nas evidências
externas; não são reproduzidos aqui para manter o registo neutro e evitar
copiar texto de UI do artefacto.

## Pesquisas de procedimentos (literal, cobertura parcial)

- `overcut`: 0 procedimentos com esse literal no nome.
- `perforat`: 0 procedimentos.
- `sublayer`/`cutthrough`/`flood`/`passthrough`/`priority`: não concluídos ou
  vazios em lotes interrompidos.

Interpretação cautelosa: nomes de procedimento podem não preservar os literais de
UI; ausência no nome não implica ausência de implementação. É necessário seguir
por xrefs das strings encontradas e análise de função.

## Xrefs (parcial)

- Para a string `overcut` (endereço interno do snapshot): 2 referências
  observadas em código (`0x1404024b3`, `0x140404534` no espaço de endereços do
  snapshot). Não foram ainda resolvidas as funções contentoras nem descompiladas.
- Xrefs das restantes strings de overcut/perforação/sublayer: não concluídas.

## Lacunas e próximos passos F1b

1. **Retomar no snapshot existente** (se ainda válido no worker) ou reabrir com
   prazo alargado; evitar pesquisas amplas em lote único.
2. **Resolver xrefs** das strings P0 (overcut, perforação, subcamadas,
   cut-through, potência min/máx, flood fill, pass-through, prioridade) e obter
   função contentora + descompilação/pseudocódigo apenas para as funções
   relevantes.
3. **PDB**: o Ghidra reportou PDB referenciado com estado desconhecido; avaliar
   pré-script/ajuste de caminho de símbolos suportado pelo REA antes de nova
   importação pesada. Não copiar PDB para o repo.
4. **Registo final F1b**: quando houver funções/xrefs suficientes, actualizar
   este documento com factos neutros (papéis de função, parâmetros observados,
   fluxos de dados) sem nomes/caminhos do artefacto.

## Artefactos externos

- Raw REA JSON e snapshot mantidos em área de trabalho externa (fora do repo),
  por conterem identificadores do artefacto; não copiar para o repo.
- Notas externas F1a/F2 mantidas fora do repo pelo mesmo motivo.
