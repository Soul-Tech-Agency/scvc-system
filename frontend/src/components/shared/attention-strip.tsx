import { TriangleAlert } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export type AttentionLine = {
  id: string;
  text: string;
  actions: ReactNode;
};

export function AttentionButton({ className, ...props }: ComponentProps<typeof Button>) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      {...props}
      className={cn("text-foreground max-md:h-12 max-md:w-full", className)}
    />
  );
}

export function AttentionStrip({
  title,
  lines,
  className,
}: {
  title: string;
  lines: readonly AttentionLine[];
  className?: string;
}) {
  if (lines.length === 0) return null;

  return (
    <Alert variant="warning" role="status" className={className}>
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>
        <h2 className="text-sm font-medium">{title}</h2>
      </AlertTitle>
      <AlertDescription>
        <ul className="flex flex-col gap-2">
          {lines.map((line) => (
            <li
              key={line.id}
              className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between md:gap-4"
            >
              <span>{line.text}</span>
              {line.actions ? (
                <span className="flex flex-col gap-2 md:shrink-0 md:flex-row">{line.actions}</span>
              ) : null}
            </li>
          ))}
        </ul>
      </AlertDescription>
    </Alert>
  );
}
