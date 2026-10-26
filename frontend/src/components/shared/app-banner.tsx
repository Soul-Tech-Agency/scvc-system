"use client";

import { WifiOff } from "lucide-react";
import type { ReactNode } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { useOnlineStatus } from "@/lib/use-online-status";

export function AppBanner({ children }: { children?: ReactNode }) {
  const isOnline = useOnlineStatus();

  if (isOnline && !children) return null;

  return (
    <div className="flex flex-col gap-2 px-4 pt-4 empty:hidden md:px-6 print:hidden">
      {isOnline ? null : (
        <Alert variant="warning" role="status">
          <WifiOff aria-hidden="true" className="size-5" />
          <AlertDescription>
            Sem conexão com a internet. Você pode ver o que já carregou, mas
            não pode salvar.
          </AlertDescription>
        </Alert>
      )}
      {children}
    </div>
  );
}
