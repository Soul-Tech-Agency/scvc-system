"use client";

import { format } from "date-fns";
import { CalendarDays } from "lucide-react";
import { ptBR } from "react-day-picker/locale";
import { useState, type ComponentProps } from "react";

import { OPTIONAL_MARK } from "@/components/shared/form-field";
import { Calendar } from "@/components/ui/calendar";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "@/components/ui/input-group";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { formatCalendarDate } from "@/lib/formatters";
import { maskDate } from "@/lib/masks";
import { todayInBrasilia } from "@/lib/period";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { useMediaQuery } from "@/lib/use-media-query";
import { useSpendPressesOutside } from "@/lib/use-spend-presses-outside";
import { isCalendarDate, parseBrazilianDate } from "@/lib/validators";

export const OPEN_CALENDAR_LABEL = "Abrir calendário";
export const DATE_PLACEHOLDER = "dd/mm/aaaa";

export type DateInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
  calendarLabel?: string;
};

function fieldName(input: HTMLInputElement | null): string | null {
  const text = input?.labels?.[0]?.textContent?.trim() ?? "";
  const label = text.endsWith(OPTIONAL_MARK) ? text.slice(0, -OPTIONAL_MARK.length).trim() : text;
  return label || input?.getAttribute("aria-label") || null;
}

function toLocalDate(date: string): Date {
  const [year, month, day] = date.split("-").map(Number);
  return new Date(year, month - 1, day);
}

export function dateInputText(value: string): string {
  return isCalendarDate(value) ? formatCalendarDate(value) : value;
}

export function DateInput({
  value,
  onChange,
  className,
  disabled,
  calendarLabel = OPEN_CALENDAR_LABEL,
  ref,
  ...props
}: DateInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [open, setOpen] = useState(false);
  const [hint, setHint] = useState(false);
  const [today, setToday] = useState<Date | null>(null);
  const [name, setName] = useState(calendarLabel);
  const selected = isCalendarDate(value) ? toLocalDate(value) : undefined;

  const changeText = (text: string) => {
    const masked = maskDate(text);
    onChange(parseBrazilianDate(masked) ?? masked);
  };

  const changeOpen = (next: boolean) => {
    if (next) {
      setToday(toLocalDate(todayInBrasilia()));
      setName(fieldName(input.current) ?? calendarLabel);
    }
    setHint(false);
    setOpen(next);
  };

  const { field, panel } = useSpendPressesOutside(open, () => changeOpen(false));

  const calendarButton = (
    <InputGroupButton
      size="icon-sm"
      aria-label={calendarLabel}
      disabled={disabled}
      className="max-md:size-11"
      onPointerEnter={() => setHint(true)}
      onPointerLeave={() => setHint(false)}
    >
      <CalendarDays aria-hidden="true" />
    </InputGroupButton>
  );

  return (
    <InputGroup ref={field} data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        placeholder={DATE_PLACEHOLDER}
        {...props}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        disabled={disabled}
        value={dateInputText(value)}
        ref={input}
        onChange={(event) => {
          track(event);
          changeText(event.target.value);
        }}
        className="tabular-nums"
      />
      <InputGroupAddon align="inline-end">
        <Popover open={open} onOpenChange={changeOpen}>
          {isDesktop ? (
            <TooltipProvider>
              <Tooltip open={hint && !open} onOpenChange={(next) => !next && setHint(false)}>
                <TooltipTrigger asChild>
                  <PopoverTrigger asChild>{calendarButton}</PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{calendarLabel}</TooltipContent>
              </Tooltip>
            </TooltipProvider>
          ) : (
            <PopoverTrigger asChild>{calendarButton}</PopoverTrigger>
          )}
          <PopoverContent
            ref={panel}
            aria-label={name}
            align="end"
            className="w-auto p-0"
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              panel.current?.querySelector<HTMLElement>("td button[tabindex='0']")?.focus({ preventScroll: true });
            }}
          >
            <Calendar
              mode="single"
              locale={ptBR}
              autoFocus
              selected={selected}
              defaultMonth={selected ?? today ?? undefined}
              today={today ?? undefined}
              onSelect={(date) => {
                if (!date || !open) return;
                onChange(format(date, "yyyy-MM-dd"));
                setOpen(false);
              }}
            />
          </PopoverContent>
        </Popover>
      </InputGroupAddon>
    </InputGroup>
  );
}
