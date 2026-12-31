"use client";

import { CalendarDays, Check, ChevronLeft, ChevronRight } from "lucide-react";
import { useState, type ComponentProps } from "react";

import { Button } from "@/components/ui/button";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "@/components/ui/input-group";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import {
  MONTH_NAMES,
  MONTH_PLACEHOLDER,
  MONTH_SHORT_NAMES,
  currentMonthInBrasilia,
  isYearMonth,
  maskMonth,
  monthInputText,
  parseBrazilianMonth,
  toYearMonth,
  yearMonthParts,
} from "@/lib/month";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { useMediaQuery } from "@/lib/use-media-query";
import { useSpendPressesOutside } from "@/lib/use-spend-presses-outside";
import { cn } from "@/lib/utils";

export const OPEN_MONTHS_LABEL = "Abrir os meses";
export const PREVIOUS_YEAR_LABEL = "Ano anterior";
export const NEXT_YEAR_LABEL = "Próximo ano";
export const MONTHS_SHEET_DESCRIPTION = "Escolha o mês.";
export const MONTHS_LABEL = "Meses";

export type MonthInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
  sheetTitle?: string;
  latestMonth?: string;
};

function MonthGrid({
  value,
  current,
  latest,
  onChoose,
}: {
  value: string;
  current: string;
  latest?: string;
  onChoose: (month: string) => void;
}) {
  const chosen = isYearMonth(value) ? value : null;
  const [year, setYear] = useState(() => yearMonthParts(chosen ?? current).year);
  const latestYear = latest ? yearMonthParts(latest).year : null;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={PREVIOUS_YEAR_LABEL}
          className="max-md:size-11"
          onClick={() => setYear((each) => each - 1)}
        >
          <ChevronLeft aria-hidden="true" />
        </Button>
        <p aria-live="polite" className="text-sm font-medium tabular-nums">
          {year}
        </p>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={NEXT_YEAR_LABEL}
          disabled={latestYear !== null && year >= latestYear}
          className="max-md:size-11"
          onClick={() => setYear((each) => each + 1)}
        >
          <ChevronRight aria-hidden="true" />
        </Button>
      </div>
      <ul className="grid grid-cols-3 gap-1">
        {MONTH_SHORT_NAMES.map((short, index) => {
          const month = toYearMonth(year, index + 1);
          const isChosen = month === chosen;
          const isCurrent = month === current;
          const unavailable = latest !== undefined && month > latest;
          const autoFocus = !unavailable && (chosen ? isChosen : isCurrent);
          return (
            <li key={short}>
              <Button
                type="button"
                variant={isChosen ? "secondary" : "ghost"}
                aria-label={`${MONTH_NAMES[index]} de ${year}`}
                aria-pressed={isChosen}
                aria-current={isCurrent ? "date" : undefined}
                autoFocus={autoFocus}
                data-start={autoFocus || undefined}
                aria-disabled={unavailable || undefined}
                onClick={() => {
                  if (!unavailable) onChoose(month);
                }}
                className={cn(
                  "h-9 w-full gap-1 max-md:h-11",
                  isCurrent && "font-semibold underline underline-offset-4",
                  unavailable && "cursor-not-allowed opacity-50",
                )}
              >
                {isChosen ? <Check aria-hidden="true" className="size-4" /> : null}
                {short}
              </Button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function MonthInput({
  value,
  onChange,
  className,
  disabled,
  sheetTitle,
  latestMonth,
  ref,
  ...props
}: MonthInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [open, setOpen] = useState(false);
  const [current, setCurrent] = useState(() => currentMonthInBrasilia());
  const [title, setTitle] = useState(sheetTitle ?? MONTHS_LABEL);

  const changeText = (text: string) => {
    const masked = maskMonth(text);
    onChange(parseBrazilianMonth(masked) ?? masked);
  };

  const changeOpen = (next: boolean) => {
    if (next) {
      setCurrent(currentMonthInBrasilia());
      setTitle(sheetTitle ?? (input.current?.labels?.[0]?.textContent?.trim() || MONTHS_LABEL));
    }
    setOpen(next);
  };

  const { field, panel } = useSpendPressesOutside(open && isDesktop, () => changeOpen(false));

  const choose = (month: string) => {
    if (!open) return;
    onChange(month);
    setOpen(false);
  };

  const button = (
    <InputGroupButton
      size="icon-sm"
      aria-label={OPEN_MONTHS_LABEL}
      disabled={disabled}
      className="max-md:size-11"
    >
      <CalendarDays aria-hidden="true" />
    </InputGroupButton>
  );

  const grid = <MonthGrid value={value} current={current} latest={latestMonth} onChoose={choose} />;

  return (
    <InputGroup ref={field} data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        placeholder={MONTH_PLACEHOLDER}
        {...props}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        disabled={disabled}
        value={monthInputText(value)}
        ref={input}
        onChange={(event) => {
          track(event);
          changeText(event.target.value);
        }}
        className="tabular-nums"
      />
      <InputGroupAddon align="inline-end">
        {isDesktop ? (
          <Popover open={open} onOpenChange={changeOpen}>
            <PopoverTrigger asChild>{button}</PopoverTrigger>
            <PopoverContent
              ref={panel}
              align="end"
              aria-label={title}
              className="w-72 p-3"
              onOpenAutoFocus={(event) => {
                const month = panel.current?.querySelector<HTMLElement>("[data-start]");
                if (!month) return;
                event.preventDefault();
                month.focus({ preventScroll: true });
              }}
            >
              {grid}
            </PopoverContent>
          </Popover>
        ) : (
          <Sheet open={open} onOpenChange={changeOpen}>
            <SheetTrigger asChild>{button}</SheetTrigger>
            <SheetContent side="bottom" className="max-h-svh overflow-y-auto">
              <SheetHeader>
                <SheetTitle>{title}</SheetTitle>
                <SheetDescription className="sr-only">{MONTHS_SHEET_DESCRIPTION}</SheetDescription>
              </SheetHeader>
              <div className="px-4 pb-4">{grid}</div>
            </SheetContent>
          </Sheet>
        )}
      </InputGroupAddon>
    </InputGroup>
  );
}
