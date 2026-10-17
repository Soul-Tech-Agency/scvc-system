import { Check, CircleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { cn } from "@/lib/utils";

export const STEPS_NAV_LABEL = "Etapas";

export type StepProgressState = "done" | "current" | "error" | "todo";

export type StepProgressItem = {
  id: string;
  name: string;
  state: StepProgressState;
};

export type StepProgressProps = {
  items: readonly StepProgressItem[];
  current: number;
  onSelect?: (index: number) => void;
  action?: ReactNode;
  className?: string;
};

const STATE_WORDS: Record<StepProgressState, string> = {
  done: "concluída",
  current: "atual",
  error: "com erro",
  todo: "ainda não preenchida",
};

export function stepPositionText(index: number, total: number): string {
  return `Etapa ${index + 1} de ${total}`;
}

function StepCircle({ index, state }: { index: number; state: StepProgressState }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex size-7 shrink-0 items-center justify-center rounded-full border text-xs font-medium tabular-nums",
        state === "current" && "border-primary bg-primary text-primary-foreground",
        state === "done" && "border-primary text-primary",
        state === "error" && "border-destructive text-destructive",
        state === "todo" && "border-input text-muted-foreground",
      )}
    >
      {state === "done" ? (
        <Check className="size-4" />
      ) : state === "error" ? (
        <CircleAlert className="size-4" />
      ) : (
        index + 1
      )}
    </span>
  );
}

function StepLabel({
  item,
  index,
  total,
}: {
  item: StepProgressItem;
  index: number;
  total: number;
}) {
  return (
    <>
      <StepCircle index={index} state={item.state} />
      <span
        className={cn(
          "text-sm",
          item.state === "current" && "font-semibold",
          item.state === "todo" && "text-muted-foreground",
        )}
      >
        {item.name}
      </span>
      <span className="sr-only">{`, etapa ${index + 1} de ${total}, ${STATE_WORDS[item.state]}`}</span>
    </>
  );
}

export function StepProgress({ items, current, onSelect, action, className }: StepProgressProps) {
  const total = items.length;
  const many = total > 1;

  return (
    <div className={cn("flex flex-col gap-3", className)}>
      {many ? (
        <nav aria-label={STEPS_NAV_LABEL} className="hidden md:block">
          <ol className="flex flex-wrap items-center gap-2">
            {items.map((item, index) => {
              const reachable =
                onSelect !== undefined &&
                index !== current &&
                (item.state === "done" || item.state === "error");
              return (
                <li key={item.id} className="flex items-center gap-2">
                  {index > 0 ? <span aria-hidden="true" className="h-px w-6 bg-border" /> : null}
                  {reachable ? (
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="h-auto min-h-8 gap-2 px-1.5 py-0.5 md:h-auto"
                      onClick={() => onSelect(index)}
                    >
                      <StepLabel item={item} index={index} total={total} />
                    </Button>
                  ) : (
                    <span
                      aria-current={index === current ? "step" : undefined}
                      className="flex min-h-8 items-center gap-2 px-1.5"
                    >
                      <StepLabel item={item} index={index} total={total} />
                    </span>
                  )}
                </li>
              );
            })}
          </ol>
        </nav>
      ) : null}
      <div className="flex min-h-11 items-center justify-between gap-4 md:min-h-10">
        {many ? (
          <p className="text-sm text-muted-foreground">{stepPositionText(current, total)}</p>
        ) : (
          <span />
        )}
        {action}
      </div>
      {many ? (
        <Progress
          aria-hidden="true"
          value={((current + 1) / total) * 100}
          className="md:hidden"
        />
      ) : null}
    </div>
  );
}
