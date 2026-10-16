"use client";

import { Info } from "lucide-react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { cn } from "@/lib/utils";

import { keyEndingText } from "./integration-key-labels";

export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";

export function KeyEnding({ lastFour, className }: { lastFour: string; className?: string }) {
  return (
    <span className={className}>
      <span aria-hidden="true" className="font-mono">
        {`••••${lastFour}`}
      </span>
      <span className="sr-only">{keyEndingText(lastFour)}</span>
    </span>
  );
}

export function ReadOnlyNotice() {
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
    </Alert>
  );
}

export function PermissionsText({
  lines,
  className,
}: {
  lines: readonly string[];
  className?: string;
}) {
  return (
    <ul className={cn("flex flex-col gap-1", className)}>
      {lines.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  );
}
