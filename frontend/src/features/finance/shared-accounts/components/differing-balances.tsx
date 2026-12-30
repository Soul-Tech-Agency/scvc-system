"use client";

import { ErrorAlert } from "@/components/shared/error-state";
import { Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { errorMessage } from "@/lib/api/api-error";

import { titleHref } from "../../lib/paths";
import { useDifferingBalances } from "../api/both-sides";
import { BOTH_SIDES_TEXTS as TEXTS, openThere, seeDifferingName } from "../texts";

export function DifferingBalances() {
  const balances = useDifferingBalances();
  if (balances.isError) {
    return (
      <div className="mt-6">
        <ErrorAlert message={errorMessage(balances.error)} onRetry={() => void balances.refetch()} />
      </div>
    );
  }
  const rows = balances.data ?? [];
  if (rows.length === 0) return null;
  return (
    <section aria-labelledby="acertos-diferentes" className="mt-6 flex flex-col gap-3">
      <h2 id="acertos-diferentes" className="text-lg font-semibold">
        {TEXTS.differingTitle}
      </h2>
      <p className="text-sm text-muted-foreground">{TEXTS.differingHelp}</p>
      <ul aria-labelledby="acertos-diferentes" className="flex flex-col gap-3">
        {rows.map((row) => (
          <li key={row.title_id} className="flex flex-col gap-2 surface p-3">
            <dl className="grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 text-sm">
              <dt className="text-muted-foreground">{TEXTS.here}</dt>
              <dd className="text-right">
                <Money value={row.open_amount} />
              </dd>
              <dt className="text-muted-foreground wrap-anywhere">{openThere(row.other_company_name)}</dt>
              <dd className="text-right">
                <Money value={row.other_open_amount} />
              </dd>
            </dl>
            <TextLink
              href={titleHref(row.title_id, "receivable")}
              aria-label={seeDifferingName(row.other_company_name, row.open_amount)}
              className="self-start"
            >
              {TEXTS.see}
            </TextLink>
          </li>
        ))}
      </ul>
    </section>
  );
}
