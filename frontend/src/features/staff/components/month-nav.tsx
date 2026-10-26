"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";

import { Button } from "@/components/ui/button";
import { addMonths } from "@/lib/month";

import { monthTitle } from "../lib/time";

export function MonthNav({
  month,
  min,
  max,
  onChange,
}: {
  month: string;
  min: string | null;
  max: string;
  onChange: (month: string) => void;
}) {
  return (
    <div className="flex items-center gap-3">
      <Button
        type="button"
        variant="outline"
        size="icon"
        className="size-12"
        aria-label="Mês anterior"
        disabled={min !== null && month <= min}
        onClick={() => onChange(addMonths(month, -1))}
      >
        <ChevronLeft aria-hidden="true" />
      </Button>
      <h2 className="text-lg font-semibold">{monthTitle(month)}</h2>
      <Button
        type="button"
        variant="outline"
        size="icon"
        className="size-12"
        aria-label="Próximo mês"
        disabled={month >= max}
        onClick={() => onChange(addMonths(month, 1))}
      >
        <ChevronRight aria-hidden="true" />
      </Button>
    </div>
  );
}
