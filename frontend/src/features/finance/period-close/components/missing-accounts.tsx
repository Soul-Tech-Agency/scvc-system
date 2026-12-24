import { Fragment } from "react";

import { TextLink } from "@/components/shared/text-link";
import { cn } from "@/lib/utils";

import { reconciliationPath } from "../lib/paths";
import { MONTH_TEXTS } from "../lib/texts";

export type MissingAccount = { id: string; name: string };

export function MissingAccounts({
  month,
  accounts,
  id,
  className,
}: {
  month: string;
  accounts: readonly MissingAccount[];
  id?: string;
  className?: string;
}) {
  return (
    <p id={id} className={cn("text-sm", className)}>
      {MONTH_TEXTS.missing}
      {accounts.map((account, index) => (
        <Fragment key={account.id}>
          {index > 0 ? ", " : null}
          <TextLink href={reconciliationPath(month, account.id)}>{account.name}</TextLink>
        </Fragment>
      ))}
      .
    </p>
  );
}
