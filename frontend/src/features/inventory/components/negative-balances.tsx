"use client";

import { TriangleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useActiveCompany } from "@/lib/account/active-company-context";

import { useNegativeBalanceCount } from "../api/stock-balances";
import { NEGATIVE_BALANCE_TEXTS, negativeBalanceCountText } from "../lib/labels";

export function NegativeBalanceBadge() {
  return (
    <Badge variant="warning">
      <TriangleAlert aria-hidden="true" data-icon="inline-start" />
      {NEGATIVE_BALANCE_TEXTS.badge}
    </Badge>
  );
}

export function NegativeBalancesNotice({
  showAction,
  onShow,
}: {
  showAction: boolean;
  onShow: () => void;
}) {
  const count = useNegativeBalanceCount();
  const merchant = useActiveCompany()?.company.kind === "grain_merchant";
  if (count.data === undefined || count.data === 0) return null;
  return (
    <Alert variant="warning" role="status" className="mb-4">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{negativeBalanceCountText(count.data)}</AlertTitle>
      <AlertDescription>
        <p>{merchant ? NEGATIVE_BALANCE_TEXTS.noticeMerchant : NEGATIVE_BALANCE_TEXTS.notice}</p>
        {showAction ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="mt-2 text-foreground max-md:h-11 max-md:w-full"
            onClick={onShow}
          >
            {NEGATIVE_BALANCE_TEXTS.noticeAction}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
