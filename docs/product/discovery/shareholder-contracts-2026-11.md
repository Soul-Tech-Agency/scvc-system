# Discovery: contracts in the name of a sócio (2026-11-06)

**Status:** answered by the user on 2026-11-07 (1a, 2a, 3a, 4a, 5a, 6a, 7a = decisions 5a to 11a). **Spec:** [shareholder-contracts](../features/shareholder-contracts.md). **Backlog row:** #75 (proposed).

## Confirmed by the user

"O sócio X vende soja dele para a trading Y, mas o contrato tem que sair no nome dele." The sócio, not the company, is the seller side of the sale contract, selling his own grain (variant a; relayed by the Maestro, 2026-11-06).

## What the system does today [fact]

- **Contract:** the partner is only the counterparty; the company is always the other side ([contracts](../../../backend/crates/finance/docs/contracts.md)).
- **Stock:** an exit from a sócio's balance is a withdrawal, never a sale, and charges him the drying and cleaning fee as a receivable ([purchases, sales, withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md)).
- **NF-e:** the emitter is always the company, with the company's A1 certificate ([issuing](../../../backend/crates/fiscal/docs/issuing.md)). There is no certificate or fiscal profile per sócio.
- **Invoice import:** a note whose issuer and recipient are both other than the company is refused ([invoice-import](../features/invoice-import.md) AC-3, AC-23, on `build/po-invoice-import`). So a note from Marco to Trading Y could not be imported as the rules stand.
- **Harvest position and receiving capacity:** a sócio's grain is "da casa", never third parties' ([harvest position](../../../backend/crates/finance/docs/harvest-position.md), [receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md)). A sale contract today feeds the company's sold totals and its receivables.
- **Earlier request:** on 2026-11-05 the user asked to choose, on a sale contract, whether the corn comes from a sócio or from the merchant's own stock ([decisions](../../delivery/decisions.md)). Question 7 checks how the two relate.

## Questions for the user

**Exemplo usado nas perguntas:** Marco é sócio e tem 20.210 sacas de soja no armazém da empresa. Ele vende 5.000 sacas para a Trading Y, e o contrato sai no nome dele, como vendedor. Os números são só ilustração.

**1. Quem emite a nota da venda?**
- **(a) Marco emite fora do sistema** (nota de produtor, portal da SEFAZ ou contador), e a nota fica guardada no contrato. O sistema não emite nada em nome dele. **Recomendo esta**, por ser a entrega mais rápida.
- **(b) O sistema emite no nome e CPF de Marco.** Exige certificado digital e cadastro fiscal de cada sócio, e é bem mais trabalho.

Em qualquer opção, vale confirmar com o contador qual nota a empresa precisa emitir quando o grão sai do armazém dela.

**2. O grão sai do saldo de Marco, com taxa?** Cada carga para a Trading Y sai do saldo de Marco e fica ligada ao contrato. Não sai do estoque da empresa. Hoje toda saída do saldo de um sócio cobra a taxa de secagem e limpeza por saca.
- **(a) Cobrar a taxa, como hoje.** **Recomendo esta**, porque não muda uma regra que já existe.
- **(b) Não cobrar a taxa nas cargas desses contratos.**

**3. Quem recebe o dinheiro, e o financeiro registra?**
- **(a) A Trading Y paga direto a Marco.** Nada entra nas contas a receber nem no caixa da empresa, e o contrato mostra só quantidade, preço e entregas. Comissão de corretor, se houver, também fica fora do financeiro da empresa. **Recomendo esta**, porque não mistura o dinheiro do sócio com o da empresa.
- **(b) A Trading Y paga à empresa, e a empresa repassa a Marco.** Viram uma conta a receber e uma conta a pagar, e o dinheiro passa pelo caixa da empresa. Vale ouvir o contador antes.

**4. Como aparece na posição da safra e na capacidade de recebimento?**
- **(a) Não conta como venda da empresa.** Fica fora do vendido, do resultado da safra e dos totais de contratos, e aparece numa lista à parte, "Contratos de sócios". O saldo de Marco cai conforme as cargas saem, e a capacidade de recebimento não muda, porque o grão dele já não conta como de terceiros. **Recomendo esta.**
- **(b) Somar nos totais de venda da empresa.** O resultado da safra passaria a incluir um negócio que não é da empresa.

**5. Só contratos de venda, ou de compra também?** Compra seria, por exemplo, Marco comprando soja de João no nome dele.
- **(a) Só venda agora.** **Recomendo esta**: é o caso que você pediu, e a compra pode vir depois.
- **(b) Venda e compra já na primeira entrega.**

**6. Quem pode ver e criar esses contratos?** Só sócios cadastrados nas configurações podem ser o vendedor.
- **(a) Permissão própria, "Contratos de sócios".** Só o dono e quem a receber criam e veem o preço. Quem pesa vê só número, sócio, comprador e quantidade, para ligar a carga. **Recomendo esta**, porque é negócio pessoal do sócio.
- **(b) As mesmas permissões dos contratos de hoje.** Quem vê contratos veria também o preço e o comprador dos negócios de Marco.

**7. O pedido de 05/11 é outra coisa?** Naquele pedido, o contrato é da empresa e você escolhe se o milho vem de um sócio ou do estoque próprio. Neste, o contrato é do sócio.
- **(a) São dois casos, e os dois valem.** **Recomendo esta**, porque a pergunta de hoje fala em contrato no nome do sócio, e o pedido de 05/11 não.
- **(b) É o mesmo pedido, e este substitui o anterior.**

## Consequences to carry into the spec

- Question 1a needs a way to keep the sócio's note. AC-3 and AC-23 of invoice-import refuse it, so either it stays a contract attachment or those ACs and ADR 0018 change.
- Proposed defaults, to confirm in the spec: a sócio removed from the settings keeps his existing contracts; these contracts do not join the margin links between purchase and sale contracts.
- Input to request through the Maestro after the answers: Software Architect (contract side, numbering), Database Architect if the contract model changes.
