import { cn } from "@/lib/utils";

import { noLongerOwedText, type UndoneBill } from "../lib/no-longer-owed";
import { useSettlementAdvice } from "../lib/settlement-advice";

export function NoLongerOwedLine({ bill, className }: { bill: UndoneBill; className?: string }) {
  const advice = useSettlementAdvice();
  if (!bill.no_longer_owed_amount) return null;
  return (
    <span className={cn("text-sm text-muted-foreground wrap-anywhere", className)}>
      {advice(noLongerOwedText(bill.no_longer_owed_amount))}
    </span>
  );
}
