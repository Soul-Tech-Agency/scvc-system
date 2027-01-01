import type { NegativeBalanceContent } from "@/components/shared/negative-balance-confirm";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { components } from "@/lib/api/schema";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import { SALE_TRIPS_TEXTS } from "../lib/input-purchase-from-note";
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

const isTrip = (record: Registered) => record.reason === "sale_trip";

function RegisteredRecord({ record }: { record: Registered }) {
  if (record.label === null) {
    return isTrip(record) ? `Compra de uma entrega, de ${formatCalendarDate(record.date)}` : HIDDEN_RECORD;
  }
  const text = record.amount === null ? record.label : `${record.label}: ${formatMoney(record.amount)}`;
  const href = record.id === null ? undefined : PATHS[record.kind]?.(record.id);
  return href ? <OtherTabLink href={href}>{text}</OtherTabLink> : text;
}

function Records({ records }: { records: readonly Registered[] }) {
  return records.map((record, index) => (
    <span key={record.id ?? index} className="mt-2 block font-medium wrap-anywhere text-foreground">
      <RegisteredRecord record={record} />
    </span>
  ));
}

export function repeatedSuppliesContent(refusal: unknown, canLink: boolean): NegativeBalanceContent {
  const found = isApiError(refusal) ? refusal.details.registered : null;
  const records: Registered[] = Array.isArray(found) ? found : [];
  const trips = records.filter(isTrip);
  const sameAmount = records.filter((record) => !isTrip(record));
  const hasTrips = trips.length > 0;
  return {
    title: hasTrips ? SALE_TRIPS_TEXTS.title : "Esta compra parece repetida",
    description: (
      <>
        <span className="block">{errorMessage(refusal)}</span>
        {hasTrips ? (
          <>
            <Records records={trips} />
            <span className="mt-2 block">{SALE_TRIPS_TEXTS.advice}</span>
          </>
        ) : null}
        {hasTrips && sameAmount.length > 0 ? (
          <span className="mt-4 block">{SALE_TRIPS_TEXTS.alsoSameAmount}</span>
        ) : null}
        <Records records={sameAmount} />
        {hasTrips && sameAmount.length === 0 ? null : (
          <span className="mt-2 block">
            {`Se for a mesma compra, não registre de novo: ${
              canLink ? "volte para a nota e use Editar para ligá-la" : "peça a quem edita as notas para ligar esta"
            } a esse registro.`}
          </span>
        )}
      </>
    ),
    confirmLabel: "Registrar mesmo assim",
    pendingLabel: "Registrando…",
  };
}
