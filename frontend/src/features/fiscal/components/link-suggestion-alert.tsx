"use client";

import { Link2 } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { Money } from "@/components/shared/formatted-values";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";

import { useUpdateInvoice } from "../api/invoices";
import type { ImportLinkSuggestion } from "../import/api-types";
import { invoiceHref } from "../lib/invoice-view";
import { ErrorNotice, REFRESH_LABEL } from "./page-parts";

export const LINK_SUGGESTION_TEXTS = {
  title: "Sugestão de vínculo",
  reason: "mesmo parceiro e mesmo valor.",
  link: "Vincular",
  linking: "Vinculando…",
  other: "Escolher outro",
  done: "Nota vinculada.",
  hasTitle: "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.",
  seeTitle: "Ver a conta",
} as const;

type Failure = { kind: "has_title" | "conflict" | "other"; message: string };

function failureOf(error: unknown): Failure {
  if (isApiError(error) && error.code === "invoice_has_title") {
    return { kind: "has_title", message: LINK_SUGGESTION_TEXTS.hasTitle };
  }
  if (isApiError(error) && error.status === 409) return { kind: "conflict", message: errorMessage(error) };
  return { kind: "other", message: errorMessage(error) };
}

export function LinkSuggestionAlert({
  invoice,
  suggestion,
  onLinked,
  onRefresh,
}: {
  invoice: Invoice;
  suggestion: ImportLinkSuggestion;
  onLinked: () => void;
  onRefresh: () => void;
}) {
  const update = useUpdateInvoice(invoice.id);
  const [failure, setFailure] = useState<Failure | null>(null);

  function handleLink() {
    setFailure(null);
    update.mutate(
      { operation: suggestion.kind, operation_id: suggestion.id },
      {
        onSuccess: () => {
          notify.success(LINK_SUGGESTION_TEXTS.done);
          onLinked();
        },
        onError: (error) => {
          const next = failureOf(error);
          if (next.kind === "other") notify.error(next.message);
          else setFailure(next);
        },
      },
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <Alert variant="info" role="status">
        <Link2 aria-hidden="true" />
        <AlertTitle>{LINK_SUGGESTION_TEXTS.title}</AlertTitle>
        <AlertDescription className="flex flex-col gap-3">
          <p>
            {suggestion.label} · <span className="tabular-nums">{formatCalendarDate(suggestion.date)}</span>
            {suggestion.total === null || suggestion.total === undefined ? null : (
              <>
                {" · "}
                <Money value={suggestion.total} />
              </>
            )}
            {`: ${LINK_SUGGESTION_TEXTS.reason}`}
          </p>
          <div className="flex flex-col gap-2 sm:flex-row">
            <PendingButton
              type="button"
              variant="outline"
              className="max-sm:h-11 max-sm:w-full"
              pending={update.isPending}
              pendingLabel={LINK_SUGGESTION_TEXTS.linking}
              onClick={handleLink}
            >
              {LINK_SUGGESTION_TEXTS.link}
            </PendingButton>
            <Button asChild type="button" variant="outline" className="max-sm:h-11 max-sm:w-full">
              <Link href={`${invoiceHref(invoice)}/editar`}>{LINK_SUGGESTION_TEXTS.other}</Link>
            </Button>
          </div>
        </AlertDescription>
      </Alert>
      {failure ? (
        <ErrorNotice message={failure.message}>
          {failure.kind === "conflict" ? (
            <Button type="button" variant="outline" onClick={onRefresh}>
              {REFRESH_LABEL}
            </Button>
          ) : null}
        </ErrorNotice>
      ) : null}
    </div>
  );
}
