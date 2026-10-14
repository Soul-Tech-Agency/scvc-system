"use client";

import { ErrorState } from "@/components/shared/error-state";
import { MAIN_CONTENT_ID } from "@/components/shared/skip-link";

export default function ErrorPage({
  retry,
}: {
  error: Error & { digest?: string };
  retry: () => void;
}) {
  return (
    <main
      id={MAIN_CONTENT_ID}
      className="flex min-h-svh items-center justify-center p-4"
    >
      <ErrorState onRetry={retry} />
    </main>
  );
}
