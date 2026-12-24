import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import { BUSY, EDITOR, RETRY } from "../lib/texts";

export type PreviewProblem = "busy" | "failed" | "refused";

export function PreviewPanel({
  ready,
  updating,
  problem,
  spoken,
  onRetry,
  className,
  children,
}: {
  ready: boolean;
  updating: boolean;
  problem: PreviewProblem | null;
  spoken: string | null;
  onRetry: () => void;
  className?: string;
  children: ReactNode;
}) {
  const body = () => {
    if (!ready || problem === "refused") {
      return <p className="text-sm text-muted-foreground">{EDITOR.previewWaiting}</p>;
    }
    if (problem === "busy") {
      return (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{BUSY}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={onRetry}>
              {RETRY}
            </Button>
          </AlertDescription>
        </Alert>
      );
    }
    if (problem === "failed") return <ErrorAlert message={EDITOR.previewFailed} onRetry={onRetry} />;
    return (
      <>
        {children}
        {spoken !== null ? <p className="text-sm text-muted-foreground">{EDITOR.previewNow}</p> : null}
      </>
    );
  };

  return (
    <section
      aria-label={EDITOR.previewRegion}
      aria-busy={(ready && updating) || undefined}
      className={className}
    >
      <div className="flex flex-col gap-3 lg:sticky lg:top-20">
        <h2 className="font-medium">{EDITOR.preview}</h2>
        {body()}
        <p role="status" className="sr-only">
          {spoken === null ? "" : EDITOR.previewAnnounce(spoken)}
        </p>
      </div>
    </section>
  );
}
