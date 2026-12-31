"use client";

import { AdvanceReturnsNotice, SettledTitleNotice } from "@/components/shared/settled-title-notice";
import { useCan } from "@/lib/account/active-company-context";
import type { ReversibleRecord } from "@/lib/records/movements";

import { useSettledTitle, type MovementOfOperation } from "../api/finance";

export const OPERATION_READ_PERMISSION: Readonly<Record<ReversibleRecord, string>> = {
  purchase: "purchase:read",
  input_purchase: "input_purchase:read",
  sale: "sale:read",
};

export function SettledTitleWarning({
  movement,
  record,
}: {
  movement: MovementOfOperation;
  record: ReversibleRecord;
}) {
  const canReadOperation = useCan(OPERATION_READ_PERMISSION[record]);
  const canReadTitles = useCan("title:read");
  const settled = useSettledTitle({ movement, record, canReadOperation, canReadTitles });
  return (
    <div aria-live="polite" className={settled ? undefined : "sr-only"}>
      {settled?.advance ? (
        <AdvanceReturnsNotice amount={settled.advance} live={false} />
      ) : settled ? (
        <SettledTitleNotice
          record={record}
          amount={settled.amount}
          titleId={settled.titleId}
          live={false}
        />
      ) : null}
    </div>
  );
}
