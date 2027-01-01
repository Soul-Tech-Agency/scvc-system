import type { NegativeBalanceContent } from "@/components/shared/negative-balance-confirm";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { components } from "@/lib/api/schema";
import { formatMoney } from "@/lib/formatters";

import { freightPath, inputPurchasePath, purchasePath, titleHref } from "../lib/paths";
import { OtherTabLink } from "./purchase-above-balance";

type Registered = components["schemas"]["ErrorRegistered"];

const HIDDEN_RECORD = "Um registro que você não pode ver";

const PATHS: Readonly<Partial<Record<string, (id: string) => string>>> = {
  purchase: purchasePath,
  input_purchase: inputPurchasePath,
  freight: freightPath,
  title: (id) => titleHref(id, "payable"),
};

function RegisteredRecord({ record }: { record: Registered }) {
  if (record.label === null) return HIDDEN_RECORD;
  const text = `${record.label}: ${formatMoney(record.amount)}`;
  const href = record.id === null ? undefined : PATHS[record.kind]?.(record.id);
  return href ? <OtherTabLink href={href}>{text}</OtherTabLink> : text;
}

export function repeatedSuppliesContent(refusal: unknown, canLink: boolean): NegativeBalanceContent {
  const found = isApiError(refusal) ? refusal.details.registered : null;
  const records: Registered[] = Array.isArray(found) ? found : [];
  return {
    title: "Esta compra parece repetida",
    description: (
      <>
        <span className="block">{errorMessage(refusal)}</span>
        {records.map((record, index) => (
          <span key={record.id ?? index} className="mt-2 block font-medium wrap-anywhere text-foreground">
            <RegisteredRecord record={record} />
          </span>
        ))}
        <span className="mt-2 block">
          {`Se for a mesma compra, não registre de novo: ${
            canLink ? "volte para a nota e use Editar para ligá-la" : "peça a quem edita as notas para ligar esta"
          } a esse registro.`}
        </span>
      </>
    ),
    confirmLabel: "Registrar mesmo assim",
    pendingLabel: "Registrando…",
  };
}
