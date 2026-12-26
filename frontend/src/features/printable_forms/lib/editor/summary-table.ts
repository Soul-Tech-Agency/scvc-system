import type { Node as PmNode } from "prosemirror-model";

import type { DataSource, Inline, TableLook } from "../../api/types";
import { tableNode } from "./convert";

export const SUMMARY_SOURCES: readonly DataSource[] = ["purchase_contract", "sale_contract"];

const text = (value: string): { content: Inline[] } => ({ content: [{ type: "text", text: value }] });

export function summaryTable(source: DataSource, look: TableLook): PmNode {
  const rows: [string, string][] = [
    [source === "sale_contract" ? "Comprador" : "Vendedor", "partner.name"],
    ["CPF/CNPJ", "partner.document"],
    ["Produto", "contract.product"],
    ["Safra", "contract.harvest"],
    ["Quantidade", "contract.quantity_sacks"],
    ["Preço por saca", "contract.price_per_sack"],
    ["Valor total", "contract.total"],
    ["Condição de pagamento", "contract.payment_condition"],
    ["Período de entrega", "contract.delivery_period"],
  ];
  return tableNode({
    look,
    header_row: true,
    columns: [
      { width: 1, align: "left" },
      { width: 2, align: "left" },
    ],
    rows: [[text("Item"), text("Informação")], ...rows.map(([label, key]) => [text(label), { content: [{ type: "variable" as const, key }] }])],
  });
}
