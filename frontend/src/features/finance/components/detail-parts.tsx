"use client";

import { CircleAlert, Info } from "lucide-react";
import type { Ref } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";

export function RefreshAlert({
  message,
  actionLabel = "Atualizar",
  onRefresh,
  alertRef,
}: {
  message: string;
  actionLabel?: string;
  onRefresh: () => void;
  alertRef?: Ref<HTMLDivElement>;
}) {
  return (
    <Alert ref={alertRef} variant="destructive" role="alert" tabIndex={-1}>
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
          {actionLabel}
        </Button>
      </AlertDescription>
    </Alert>
  );
}

export function InfoNotice({ messages }: { messages: readonly string[] }) {
  if (messages.length === 0) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>
        {messages.map((message) => (
          <p key={message}>{message}</p>
        ))}
      </AlertDescription>
    </Alert>
  );
}

export function TitleSkeleton() {
  return <Skeleton data-testid="title-skeleton" className="mb-6 h-8 w-56 max-w-full" />;
}

export function BlocksSkeleton({ blocks = 4 }: { blocks?: number }) {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: blocks }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}
