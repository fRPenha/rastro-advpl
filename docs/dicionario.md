# Dicionário SX e menu

O Rastro lê o dicionário do Protheus (SX2, SX3, SIX, SX6, SX7, SX9) e o menu
a partir de arquivos CSV. Com eles, o `brief` mostra tabela, campo e
parâmetro `MV_`, e liga as funções às validações, aos gatilhos e ao menu.

O Rastro não conecta no banco. Você exporta os CSVs com a ferramenta que já
usa e indica a pasta:

```bash
rastro index <fontes> --dict <pasta-dos-csv>
```

O Rastro guarda o caminho da pasta. Os próximos `rastro index <fontes>` relêem
os CSVs sem repetir `--dict`. O `verify --fresh` também confere os CSVs.

## Arquivos

Um CSV por tabela, com cabeçalho na primeira linha. O nome do arquivo não
diferencia maiúscula de minúscula. Arquivo que falta é ignorado.

| Arquivo | Obrigatórias | Opcionais |
|---|---|---|
| `sx2.csv` | X2_CHAVE, X2_NOME | X2_ARQUIVO, X2_MODO |
| `sx3.csv` | X3_ARQUIVO, X3_CAMPO, X3_TIPO, X3_TAMANHO | X3_DECIMAL, X3_TITULO, X3_DESCRIC, X3_VALID, X3_VLDUSER, X3_RELACAO, X3_WHEN, X3_F3, X3_CONTEXT, X3_PROPRI |
| `six.csv` | INDICE, ORDEM, CHAVE | DESCRICAO, NICKNAME, PROPRI |
| `sx6.csv` | X6_VAR | X6_FIL, X6_TIPO, X6_DESCRIC, X6_CONTEUD, X6_PROPRI |
| `sx7.csv` | X7_CAMPO, X7_SEQUENC, X7_REGRA, X7_CDOMIN | X7_TIPO, X7_SEEK, X7_ALIAS, X7_ORDEM, X7_CHAVE, X7_CONDIC, X7_PROPRI |
| `sx9.csv` | X9_DOM, X9_CDOM | X9_IDENT, X9_EXPDOM, X9_EXPCDOM |
| `menu.csv` | MODULO, CAMINHO, FUNCAO | DESCRICAO |

- Coluna obrigatória ausente: `rastro index` sai com código 2 e cita o
  arquivo e a coluna.
- Outras colunas são aceitas e aparecem no `brief`.
- Separador: `;` se o cabeçalho tiver `;`, senão `,`. Aspas duplas protegem
  separador e quebra de linha; `""` dentro de aspas vira `"`.
- Codificação: UTF-8 ou cp1252, detectada sozinha.
- O Rastro tira os espaços das pontas de cada valor. Não precisa de `TRIM`
  no `SELECT`.

As colunas de expressão (`X3_VALID`, `X3_VLDUSER`, `X3_RELACAO`, `X3_WHEN`,
`X7_REGRA`, `X7_CONDIC`) passam pelo parser. Cada chamada achada vira uma
aresta: o `brief` da função mostra, em "Chamado por", a origem no formato
`CAMPO:COLUNA`, por exemplo `` `ZZ1_COD:X3_VALID` ``. As origens do
dicionário vêm primeiro na lista.

Parâmetro com uma linha por filial (`X6_FIL`) gera um brief só, com o
conteúdo agrupado por valor. Para ver uma filial, use `MV_X@<filial>`.

`menu.csv` é formato do Rastro: `CAMINHO` é o caminho do item no menu, com
` > ` entre os níveis. O SQL abaixo monta esse arquivo.

## Exportar as SX

No dicionário em banco, cada SX é uma tabela com o código da empresa e `0`
no fim: `SX3010` é a SX3 da empresa `01`. Troque `010` pelo da sua empresa.

Os `SELECT` abaixo valem em Oracle, SQL Server e PostgreSQL. Grave o
resultado de cada um com o nome da tabela (`sx3.csv` etc.).

```sql
SELECT X2_CHAVE, X2_NOME, X2_ARQUIVO, X2_MODO
  FROM SX2010 WHERE D_E_L_E_T_ = ' ';

SELECT X3_ARQUIVO, X3_CAMPO, X3_TIPO, X3_TAMANHO, X3_DECIMAL, X3_TITULO,
       X3_DESCRIC, X3_VALID, X3_VLDUSER, X3_RELACAO, X3_WHEN, X3_F3,
       X3_CONTEXT, X3_PROPRI
  FROM SX3010 WHERE D_E_L_E_T_ = ' ';

SELECT INDICE, ORDEM, CHAVE, DESCRICAO, NICKNAME, PROPRI
  FROM SIX010 WHERE D_E_L_E_T_ = ' ';

SELECT X6_VAR, X6_FIL, X6_TIPO, X6_DESCRIC, X6_CONTEUD, X6_PROPRI
  FROM SX6010 WHERE D_E_L_E_T_ = ' ';

SELECT X7_CAMPO, X7_SEQUENC, X7_REGRA, X7_CDOMIN, X7_TIPO, X7_SEEK,
       X7_ALIAS, X7_ORDEM, X7_CHAVE, X7_CONDIC, X7_PROPRI
  FROM SX7010 WHERE D_E_L_E_T_ = ' ';

SELECT X9_DOM, X9_CDOM, X9_IDENT, X9_EXPDOM, X9_EXPCDOM
  FROM SX9010 WHERE D_E_L_E_T_ = ' ';
```

Para gravar em CSV pela linha de comando:

| Banco | Comando |
|---|---|
| Oracle (SQL*Plus 12.2+ ou SQLcl) | `SET MARKUP CSV ON`, `SPOOL sx3.csv`, o `SELECT`, `SPOOL OFF` |
| SQL Server | `sqlcmd -Q "SET NOCOUNT ON; SELECT ..." -s ";" -W -o sx3.csv` e apague a linha de traços abaixo do cabeçalho |
| PostgreSQL | `\copy (SELECT ...) TO 'sx3.csv' WITH (FORMAT csv, HEADER)` no `psql` |

Ferramenta gráfica (DBeaver, SQL Developer, SSMS) também serve: exporte o
resultado como CSV com cabeçalho.

## Exportar o menu

O menu fica nas tabelas `MPMENU_MENU`, `MPMENU_ITEM`, `MPMENU_I18N` e
`MPMENU_FUNCTION`. Item com `I_TP_MENU = '2'` chama uma função; os pais
(`I_FATHER`) são as pastas. `N_LANG = '1'` traz o texto em português. A
consulta sobe do item até a raiz e junta os textos com ` > `, sem o `&`
da tecla de atalho. `MODULO` recebe o nome do menu (`M_NAME`): função que
aparece em vários menus gera uma linha por menu.

Consulta recursiva no menu inteiro pode levar alguns minutos.

Oracle:

```sql
WITH arvore (I_ID_MENU, I_FATHER, I_ID_FUNC, CAMINHO) AS (
  SELECT I.I_ID_MENU, I.I_FATHER, I.I_ID_FUNC, CAST(REPLACE(TRIM(N.N_DESC), '&', '') AS VARCHAR2(4000))
    FROM MPMENU_ITEM I
    JOIN MPMENU_I18N N ON N.N_PAREN_ID = I.I_ID AND N.N_LANG = '1' AND N.D_E_L_E_T_ = ' '
   WHERE I.D_E_L_E_T_ = ' ' AND I.I_TP_MENU = '2'
  UNION ALL
  SELECT A.I_ID_MENU, P.I_FATHER, A.I_ID_FUNC, REPLACE(TRIM(N.N_DESC), '&', '') || ' > ' || A.CAMINHO
    FROM arvore A
    JOIN MPMENU_ITEM P ON P.I_ID = A.I_FATHER AND P.D_E_L_E_T_ = ' '
    JOIN MPMENU_I18N N ON N.N_PAREN_ID = P.I_ID AND N.N_LANG = '1' AND N.D_E_L_E_T_ = ' '
)
SELECT TRIM(M.M_NAME) AS MODULO, A.CAMINHO, TRIM(F.F_FUNCTION) AS FUNCAO
  FROM arvore A
  JOIN MPMENU_MENU M ON M.M_ID = A.I_ID_MENU AND M.D_E_L_E_T_ = ' '
  JOIN MPMENU_FUNCTION F ON F.F_ID = A.I_ID_FUNC AND F.D_E_L_E_T_ = ' '
 WHERE NOT EXISTS (SELECT 1 FROM MPMENU_ITEM X
                    WHERE X.I_ID = A.I_FATHER AND X.D_E_L_E_T_ = ' ');
```

SQL Server: mesma consulta, com três trocas.

- `WITH arvore (...)` fica igual (sem `RECURSIVE`).
- `CAST(... AS VARCHAR2(4000))` vira `CAST(... AS VARCHAR(4000))`, nas duas
  partes do `UNION ALL`.
- `... || ' > ' || A.CAMINHO` vira
  `CAST(... + ' > ' + A.CAMINHO AS VARCHAR(4000))`. `TRIM` pede
  SQL Server 2017 ou superior; antes disso use `LTRIM(RTRIM(...))`.

PostgreSQL: mesma consulta, com duas trocas.

- `WITH arvore` vira `WITH RECURSIVE arvore`.
- `VARCHAR2(4000)` vira `TEXT`.

## Limitações

- O Rastro não lê arquivo `.xnu`. Exporte o menu do banco com o SQL acima.
- `rastro index` sem `--dict` reusa a última pasta informada. Para tirar o
  dicionário do índice, apague `<fontes>/.rastro/` e indexe de novo.
- Os nomes de coluna seguem o dicionário padrão do Protheus. Coluna com
  outro nome no seu ambiente: renomeie no `SELECT` (`AS`).
