import { Info, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import type { ReversibleRecord } from "@/lib/records/movements";

const PAYABLE = {
  title: "A conta a pagar",
  link: "Ver a conta a pagar",
  path: "contas-a-pagar",
  advice: "Estorne a baixa antes, para a conta sair junto.",
};
const RECEIVABLE = {
  title: "A conta a receber",
  link: "Ver a conta a receber",
  path: "contas-a-receber",
  advice: "Estorne a baixa antes, para a conta ser estornada junto.",
};

const BY_RECORD: Readonly<
  Record<ReversibleRecord, { title: string; link: string; path: string; advice: string; operation: string }>
> = {
  purchase: { ...PAYABLE, operation: "desta compra" },
  input_purchase: { ...PAYABLE, operation: "desta compra" },
  sale: { ...RECEIVABLE, operation: "desta venda" },
};

export function settledTitleSentence(record: ReversibleRecord, amount: number | null): string {
  const { title, operation } = BY_RECORD[record];
  const settled = amount === null ? "tem baixa." : `tem baixa de ${formatMoney(amount)}.`;
  return `${title} ${operation} ${settled}`;
}

export function titleHref(record: ReversibleRecord, titleId: string): string {
  return `/financeiro/${BY_RECORD[record].path}/${titleId}`;
}

export const TITLE_HAS_SETTLEMENTS = "title_has_settlements";

export function RefusedTitleLink({ error }: { error: unknown }) {
  const details = isApiError(error) ? error.details.details : null;
  if (!Array.isArray(details)) return null;
  const found = new Map((details as { path?: unknown; message?: unknown }[]).map((item) => [item?.path, item?.message]));
  const id = found.get("title_id");
  const kind = found.get("title_kind");
  if (typeof id !== "string" || (kind !== "payable" && kind !== "receivable")) return null;
  const title = kind === "payable" ? PAYABLE : RECEIVABLE;
  return <TextLink href={`/financeiro/${title.path}/${encodeURIComponent(id)}`}>{title.link}</TextLink>;
}

export const SALE_INVOICED = "sale_invoiced";

export function RefusedNoteLinks({ error }: { error: unknown }) {
  const details = isApiError(error) ? error.details.details : null;
  if (!Array.isArray(details)) return null;
  const items = details as { path?: unknown; message?: unknown }[];
  return (
    <>
      {items.map((item, index) => {
        const number = items[index + 1];
        if (item?.path !== "invoice_id" || typeof item.message !== "string") return null;
        return (
          <span key={item.message} className="block">
            <TextLink href={`/fiscal/notas/${encodeURIComponent(item.message)}`}>
              {number?.path === "invoice_number" ? `Ver a nota ${String(number.message)}` : "Ver a nota"}
            </TextLink>
          </span>
        );
      })}
      <RefusedTitleLink error={error} />
    </>
  );
}

export function SettledTitleNotice({
  record,
  amount,
  titleId,
  live = true,
}: {
  record: ReversibleRecord;
  amount: number | null;
  titleId: string | null;
  live?: boolean;
}) {
  return (
    <Alert variant="warning" role={live ? "status" : "note"}>
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>
          {settledTitleSentence(record, amount)} {BY_RECORD[record].advice}
        </p>
        {titleId ? (
          <Link href={titleHref(record, titleId)} className="font-medium">
            {BY_RECORD[record].link}
          </Link>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export function AdvanceReturnsNotice({ amount, live = true }: { amount: number; live?: boolean }) {
  return (
    <Alert variant="info" role={live ? "status" : "note"}>
      <Info aria-hidden="true" />
      <AlertDescription>{`${formatMoney(amount)} voltam para o adiantamento do contrato.`}</AlertDescription>
    </Alert>
  );
}
