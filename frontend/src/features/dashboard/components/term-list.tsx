"use client";

import { ChevronDown, ChevronUp, Plus, Trash2, type LucideIcon } from "lucide-react";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

import { cleanFixedNumber } from "../lib/fixed-number";
import { catalogMetric } from "../lib/metrics";
import { changeMetric, type Operation, type Row } from "../lib/rows";
import { BUILDER, OPERATIONS, ORGANIZE, REMOVE, ROW } from "../lib/texts";
import { combineButtonId, termControlId, useBuilder } from "./builder-context";
import { BuilderField, OptionSelect } from "./builder-field";
import { MeasureCombobox } from "./measure-combobox";
import { MeasureFilters } from "./measure-filters";

function RowButton({
  icon: Icon,
  name,
  hint,
  disabled,
  move,
  onClick,
}: {
  icon: LucideIcon;
  name: string;
  hint: string;
  disabled?: boolean;
  move?: string;
  onClick: () => void;
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          className="max-md:size-11"
          aria-label={name}
          data-move={move}
          disabled={disabled}
          onClick={onClick}
        >
          <Icon aria-hidden="true" />
        </Button>
      </TooltipTrigger>
      <TooltipContent>{hint}</TooltipContent>
    </Tooltip>
  );
}

function CombineMenu({ groupKey }: { groupKey: string | null }) {
  const { add, isFull, isTooDeep, onMenuClosed } = useBuilder();
  const tooDeep = isTooDeep(groupKey);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          id={combineButtonId(groupKey)}
          variant="outline"
          className="self-start max-md:h-11"
          disabled={isFull}
        >
          <Plus aria-hidden="true" />
          {BUILDER.combine}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-auto min-w-60" onCloseAutoFocus={onMenuClosed}>
        <DropdownMenuItem className="max-md:min-h-11" onSelect={() => add(groupKey, "metric")}>
          {BUILDER.addMeasure}
        </DropdownMenuItem>
        <DropdownMenuItem className="max-md:min-h-11" onSelect={() => add(groupKey, "const")}>
          {BUILDER.addFixed}
        </DropdownMenuItem>
        <DropdownMenuItem
          className="max-md:min-h-11"
          disabled={tooDeep}
          onSelect={() => add(groupKey, "group")}
        >
          <span className="flex flex-col">
            <span>{BUILDER.addGroup}</span>
            {tooDeep ? <span className="text-xs text-muted-foreground">{BUILDER.groupLimit}</span> : null}
          </span>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function TermFields({ row, position }: { row: Row; position: number }) {
  const { catalog, errorAt, touch, changeTerm } = useBuilder();
  const { term, key } = row;
  if (term.kind === "group") {
    const error = errorAt(key, "group");
    return (
      <div className="flex flex-col gap-3">
        <p
          id={termControlId(key)}
          tabIndex={-1}
          data-invalid={error ? true : undefined}
          className="self-start rounded-sm font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {BUILDER.group}
        </p>
        {error ? <FieldErrorMessage id={`${termControlId(key)}-erro`} message={error} /> : null}
        <TermList rows={term.rows} groupKey={key} groupPosition={position} />
      </div>
    );
  }
  if (term.kind === "const") {
    return (
      <BuilderField
        id={termControlId(key)}
        label={BUILDER.fixed}
        error={errorAt(key, "fixed")}
        help={BUILDER.fixedHelp}
      >
        {(control) => (
          <Input
            {...control}
            inputMode="decimal"
            autoComplete="off"
            placeholder="0,00"
            className="text-right tabular-nums"
            aria-required
            value={term.text}
            onChange={(event) => changeTerm(key, { kind: "const", text: cleanFixedNumber(event.target.value) })}
            onBlur={() => touch(key, "fixed")}
          />
        )}
      </BuilderField>
    );
  }
  const isLocked = term.metric !== null && catalogMetric(catalog, term.metric) === null;
  return (
    <div className="flex flex-col gap-4">
      <BuilderField
        id={termControlId(key)}
        label={BUILDER.measure}
        error={errorAt(key, "metric")}
        help={isLocked ? BUILDER.measureLocked : undefined}
      >
        {(control) => (
          <MeasureCombobox
            {...control}
            value={term.metric}
            catalog={catalog}
            onChange={(metric) => changeTerm(key, changeMetric(term, metric, catalog))}
            onClose={() => touch(key, "metric")}
          />
        )}
      </BuilderField>
      <MeasureFilters rowKey={key} term={term} />
    </div>
  );
}

export function TermList({
  rows,
  groupKey,
  groupPosition,
}: {
  rows: readonly Row[];
  groupKey: string | null;
  groupPosition: number | null;
}) {
  const { changeOperation, move, remove, levelError } = useBuilder();
  const isSimple = groupKey === null && rows.length === 1 && rows[0].term.kind === "metric";
  const error = levelError(groupKey);
  return (
    <div className={cn("flex min-w-0 flex-col gap-4", groupKey !== null && "border-l pl-3")}>
      <ol className="flex min-w-0 flex-col gap-4">
        {rows.map((row, index) => {
          const position = index + 1;
          return (
            <li
              key={row.key}
              aria-label={ROW.label(position, groupPosition)}
              className={cn(
                "flex min-w-0 flex-col gap-3 sm:flex-row sm:items-start",
                !isSimple && "border-b pb-4 last:border-b-0 last:pb-0",
              )}
            >
              {index > 0 ? (
                <div className="w-full shrink-0 sm:mt-6 sm:w-36">
                  <OptionSelect
                    aria-label={ROW.operation(position, groupPosition)}
                    value={row.op}
                    options={OPERATIONS}
                    onChange={(value) => changeOperation(row.key, value as Operation)}
                  />
                </div>
              ) : null}
              <div className="min-w-0 flex-1">
                <TermFields row={row} position={position} />
              </div>
              {isSimple ? null : (
                <div className="flex shrink-0 sm:mt-6">
                  <RowButton
                    icon={ChevronUp}
                    name={ROW.up(position, groupPosition)}
                    hint={ORGANIZE.up}
                    move={`${row.key}:up`}
                    disabled={index === 0}
                    onClick={() => move(groupKey, index, index - 1)}
                  />
                  <RowButton
                    icon={ChevronDown}
                    name={ROW.down(position, groupPosition)}
                    hint={ORGANIZE.down}
                    move={`${row.key}:down`}
                    disabled={index === rows.length - 1}
                    onClick={() => move(groupKey, index, index + 1)}
                  />
                  <RowButton
                    icon={Trash2}
                    name={ROW.remove(position, groupPosition)}
                    hint={REMOVE.confirm}
                    onClick={() => remove(groupKey, index)}
                  />
                </div>
              )}
            </li>
          );
        })}
      </ol>
      {error ? <FieldErrorMessage id={`${combineButtonId(groupKey)}-erro`} message={error} /> : null}
      <CombineMenu groupKey={groupKey} />
    </div>
  );
}
