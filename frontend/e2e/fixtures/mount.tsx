import { NuqsAdapter } from "nuqs/adapters/react";
import type { ReactElement } from "react";
import { createRoot } from "react-dom/client";

import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";

export function mount(content: ReactElement, { maxWidth = 672 }: { maxWidth?: number } = {}): void {
  const root = document.getElementById("root");
  if (!root) throw new Error("The page has no #root");
  createRoot(root).render(
    <NuqsAdapter>
      <TooltipProvider>
        <main id="conteudo" style={{ padding: 16, maxWidth }}>
          {content}
        </main>
        <Toaster
          position="bottom-right"
          mobileOffset={{ bottom: "calc(80px + env(safe-area-inset-bottom))" }}
          duration={5000}
          hotkey={[]}
          customAriaLabel="Notificações"
        />
      </TooltipProvider>
    </NuqsAdapter>,
  );
}
