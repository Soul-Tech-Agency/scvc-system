# Revisão da simulação do histórico dos sócios (S5)

**Route:** **none. There is no screen in the system for this.** The history move is an operations task: a read-only dry run (SQL under the `scvc_dryrun` role) and an `ops` command that applies only what the user approved (ADR 0047 D9). This file designs **what the user reads and answers**: the review sheet, its wording, and the trace the move leaves on the screens that already exist · **Users:** the owner (reads, decides, says “pode aplicar”); the Maestro prepares the sheet; DevOps runs the command · **Company kinds:** `grain_merchant` only · **Status:** proposed

Rules: `docs/product/features/partner-current-account.md` AC-24, AC-24a, AC-24b (decisions F-3, F-5, F-9, G-1 to G-5, H-1, H-2, H-4); ADR 0047 D9 (D9.1 checks SH-0 to SH-7, D9.2 apply, D9.3 what S5 never does), D11, `production-data.md`. Texts: all proposto unless *existente*; names of real people are **not** written in this repository: the sócios are the labels **S1** and **S2** here, and the sheet the Maestro sends privately uses their real names.

## Why no screen

The move runs **once**, on a named dry run, before the months close; it has no daily user and its inputs are production figures that must stay out of the repository and out of logs. A screen would add a write path (an owner button that changes past records) that the ADR deliberately keeps behind “pode aplicar”, a file hash and an operations command. **Recommendation: no screen** (question 1).

```mermaid
flowchart TD
    A["Maestro pede a simulação (SQL somente leitura)"] --> B["Folha de revisão (privada) para o dono"]
    B --> C{"Dono confere cada item"}
    C -->|"corrigir"| A
    C -->|"pode aplicar (lista nomeada)"| D["Comando ops grava só a lista aprovada"]
    D --> E["Conferência depois: nada além da lista mudou"]
    E --> F["Extrato do sócio mostra Lançamento do histórico"]
    C -->|"não aplicar"| G["Nada muda"]
```

## 1. The review sheet (what the owner reads)

A private document (a table per sócio, sent outside the repository, never committed) that uses the system's words and the same sentences the screens use. It lists **each item with what will be posted and how it stands today**, in this order. The sheet's own wording (proposto):

| Block | What it says | Source check |
|---|---|---|
| Cabeçalho | “Simulação do histórico de {S1}. Nada foi alterado. Só vale se você disser ‘pode aplicar’ a esta lista.” and the run's code and date | SH-0 (fingerprints of balances, reports and counts before) |
| 1. Compra de milho de {dd/MM/yyyy} | a **crédito** of the conta's amount; how the conta stands today: “em aberto”, or “já paga por {conta}, em {data}”. For a part already paid from an account: two lines, “crédito da compra: R$ x” and “débito do pagamento em dinheiro: R$ y”, and the sentence “A baixa que saiu da conta do banco não é desfeita; o extrato mostra os dois fatos e o saldo os soma.” | SH-1 |
| 2. O empréstimo | a **débito** per record found, with company, conta, lançamento and pagamento entre companhias that hold it; records found in **another company** are listed and not posted (question 4) | SH-2 |
| 3. Contas pagas pela Cerealista em nome do sócio | each marked conta: the débito of what was paid; its month and whether it is open or closed; per open month, the **total de despesas antes e depois** of the move (the conta changes category to “Por conta de sócio”); a conta in a closed month is listed and left as it is; salary and payroll contas are listed as **excluídas** | SH-3 |
| 4. Contagem em dobro | “Nenhum lançamento será contado duas vezes: 0 ocorrências.” (must be 0, else the sheet stops here) | SH-4 |
| 5. Grão | his corn balance in sacas, its valor de referência, the line “Saldo inicial: 0 sc, nada a lançar.”, “A cobrança em R$ não é feita agora: espera o contador e a simulação de estoque.” and the quirera in sacas, “devida em grão, nunca em R$” | SH-5 |
| 6. Aporte de {S2} | the record found (a lançamento de entrada, or a conta) and the **crédito ligado a ele**, “sem uma segunda entrada de dinheiro na conta do banco” | SH-6 |
| 7. Resultado | “Saldo de {S1} depois: A favor da empresa: R$ x. Grão devido: y sc, à parte.” and the same for {S2} | SH-7 |
| Rodapé | what is **not** done: no encontro de contas com a Fazenda, no retirada antiga, no salário, nenhum acerto em dinheiro, nenhuma cobrança do grão | D9.3 |

Numbers in the sheet follow the money rules (R$ with cents, right-aligned, tabular figures, with unit; sacas as “3.006,35 sc”); the balance is written in words (“A favor da empresa”), never signed.

### What the owner answers

Three explicit choices, written, never implied by silence (F-9, H-1):

1. **“Pode aplicar”** to the named list, naming the run code. Anything not on the list stays untouched; a changed list is a **new** dry run.
2. **“Pode mudar a categoria”** of each conta listed in block 3 (the only change to an existing record: H-1). Without this approval the move posts the ledger rows and leaves every category as it is.
3. **The loan's other-company records** (block 2): post, or leave (question 4).

## 2. What the screens show afterwards

| Screen | What appears |
|---|---|
| Statement (`shareholder-statement.md`) | each posted row is **“Lançamento do histórico”**, dated the **apply day** (never the original date), the original date in the description (“Compra de 23/09/2026”) and the muted line “Lançado nesta data. A data original está na descrição.” Reversible only by the owner (“Estornar”, `ReverseEntryDialog`), never edited |
| The conta of the purchase | its baixa row reads “Lançamento do histórico” (`shareholder-title-settle.md`, Baixas table) |
| The marked contas (`title.md`) | the old mark of S0 ends with the reason “Lançado na conta corrente”; the section “Por conta do sócio” (`shareholder-bill.md`) shows “Cobrado do sócio” and each past baixa's débito |
| Expense and category reports | the moved contas leave the months where they were (report notes in `shareholder-bill.md`, section 4) |
| Position (`shareholder-position.md`) | the credit and the debits are no longer counted twice: the old lines of those contas leave “A Cerealista deve ao sócio” and “Contas pagas pela Cerealista em nome do sócio” |

No special banner, no “migrado” label: the history is one more kind of entry.

## 3. What the apply never does (D9.3), for the sheet and for the QA

No conversion of the grain (S3, after P-1), no old retiradas de sócio, no salário, no corn of the other sócio already paid, no Hiperagro or CTR2610 deal, no encontro entre a Cerealista e a Fazenda, no opening stock entry, no bank movement on the apply day.

## 4. Order and timing

The move must happen **before the first month close of 2026 in production**, or the user accepts the closed-month lines of block 3 (ADR 0047 D9.2). The sheet says so in its header when a close already exists: “Há meses fechados: as contas desses meses ficam como estão.”

## Acceptance criteria covered

AC-24 (dry run listed first, “pode aplicar”, reversal plus new entry, audited, before the months close), AC-24a (each item with what it will post and how it stands today; the net; no encontro with the Fazenda; the moved bills leave the reports of open months; closed months listed and left), AC-24b (the aporte linked to its record, never a second `In`), AC-9 (the apply is audited with the run code and the approved file's hash).

## Questions for the user (pt-BR wording and business)

1. **Q-UX-10: Haverá uma tela para o dono ver a simulação dentro do sistema?** Recomendado: **não**; folha privada enviada pelo Maestro, porque a simulação roda uma vez e lê números de produção que não devem ficar no repositório. Alternativa: uma tela só de leitura, “Simulação do histórico”, só para o dono (exige uma rota nova de leitura, que o ADR não tem).
2. **Q-UX-11: Como o dono responde “pode aplicar”?** Recomendado: por escrito, na conversa, citando o código da simulação (o comando guarda o código e o hash do arquivo aprovado). Alternativa: um botão no sistema (não recomendado: muda o desenho do ADR).
3. **Q-UX-12: A data dos lançamentos do histórico.** O ADR usa o **dia da aplicação** e põe a data original na descrição. Recomendado: manter, porque meses passados não se mexem. Alternativa: usar a data original (só possível em meses abertos; o ADR descarta).
4. **Q-27 (sócio), já no ADR: o empréstimo achado em outra companhia.** Recomendado: listar e **não lançar**; só o dono decide depois. Alternativa: lançar um débito único sem origem, com descrição.
