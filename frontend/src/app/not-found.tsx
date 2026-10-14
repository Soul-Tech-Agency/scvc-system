import { SearchX } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";

import { EmptyState } from "@/components/shared/empty-state";
import { MAIN_CONTENT_ID, SkipLink } from "@/components/shared/skip-link";
import { Button } from "@/components/ui/button";

export const metadata: Metadata = {
  title: "Página não encontrada",
};

export default function NotFound() {
  return (
    <>
      <SkipLink />
      <main
        id={MAIN_CONTENT_ID}
        className="flex min-h-svh items-center justify-center p-4"
      >
        <EmptyState
          icon={SearchX}
          title="Página não encontrada"
          description="Confira o endereço ou volte ao início."
          headingLevel={1}
          action={
            <Button asChild>
              <Link href="/">Ir para o início</Link>
            </Button>
          }
        />
      </main>
    </>
  );
}
