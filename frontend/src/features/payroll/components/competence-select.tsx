"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";

import { MonthInput } from "@/components/shared/month-input";
import { Button } from "@/components/ui/button";
import { addMonths, isYearMonth } from "@/lib/month";

export function CompetenceSelect({
  value,
  onChange,
  label = "Competência",
}: {
  value: string;
  onChange: (month: string) => void;
  label?: string;
}) {
  const [draft, setDraft] = useState(value);
  const [synced, setSynced] = useState(value);

  if (synced !== value) {
    setSynced(value);
    setDraft(value);
  }

  return (
    <div className="flex items-center gap-2">
      <Button
        type="button"
        variant="outline"
        size="icon"
        className="max-md:size-11"
        aria-label="Competência anterior"
        onClick={() => onChange(addMonths(value, -1))}
      >
        <ChevronLeft aria-hidden="true" />
      </Button>
      <MonthInput
        aria-label={label}
        className="w-32 max-md:w-40"
        value={draft}
        onChange={(next) => {
          setDraft(next);
          if (isYearMonth(next)) onChange(next);
        }}
      />
      <Button
        type="button"
        variant="outline"
        size="icon"
        className="max-md:size-11"
        aria-label="Próxima competência"
        onClick={() => onChange(addMonths(value, 1))}
      >
        <ChevronRight aria-hidden="true" />
      </Button>
    </div>
  );
}
