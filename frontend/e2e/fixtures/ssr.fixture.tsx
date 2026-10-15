import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { hydrateRoot } from "react-dom/client";

import { TooltipProvider } from "@/components/ui/tooltip";

import { SsrApp } from "./ssr-app";

const root = document.getElementById("root");
if (root) {
  hydrateRoot(
    root,
    <NuqsTestingAdapter>
      <TooltipProvider>
        <main id="conteudo">
          <SsrApp />
        </main>
      </TooltipProvider>
    </NuqsTestingAdapter>,
  );
}
