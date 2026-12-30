import { TriangleAlert } from "lucide-react";
import Link from "next/link";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import type { ReversibleRecord } from "@/lib/records/movements";

const PAYABLE = { title: "A conta a pagar", link: "Ver a conta a pagar", path: "contas-a-pagar" };
const RECEIVABLE = { title: "A conta a receber", link: "Ver a conta a receber", path: "contas-a-receber" };

const BY_RECORD: Readonly<
  Record<ReversibleRecord, { title: string; link: string; path: string; operation: string }>
> = {
  purchase: { ...PAYABLE, operation: "desta compra" },
  input_purchase: { ...PAYABLE, operation: "desta compra" },
  sale: { ...RECEIVABLE, operation: "desta venda" },
};

export const SETTLED_TITLE_ADVICE = "Estorne a baixa antes, para a conta sair junto.";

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
          {settledTitleSentence(record, amount)} {SETTLED_TITLE_ADVICE}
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
