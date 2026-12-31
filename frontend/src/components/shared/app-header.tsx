"use client";

import { useRef, type ReactNode } from "react";

import { useFocusBackWhenMenuCloses } from "@/components/shared/use-focus-back";
import { SidebarTrigger } from "@/components/ui/sidebar";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { useHeightVariable } from "@/lib/use-height-variable";

const MENU_TOGGLE_LABEL = "Abrir ou fechar o menu";

export function AppHeader({
  companySwitcher,
  userMenu,
}: {
  companySwitcher?: ReactNode;
  userMenu?: ReactNode;
}) {
  const opener = useRef<HTMLButtonElement>(null);
  useFocusBackWhenMenuCloses(() => opener.current?.focus());
  const measureHeight = useHeightVariable("--header-height");

  return (
    <header ref={measureHeight} className="@container/header sticky top-0 z-10 shrink-0 border-b bg-background print:hidden">
      <div className="flex min-h-[calc(3.5rem-1px)] items-center gap-2 px-4 md:px-6 @min-[18rem]/header:@max-[32rem]/header:gap-1 @min-[18rem]/header:@max-[32rem]/header:px-4 @max-[18rem]/header:flex-wrap @max-[18rem]/header:gap-0 @max-[18rem]/header:px-2">
        <Tooltip>
          <TooltipTrigger asChild>
            <SidebarTrigger
              ref={opener}
              aria-label={MENU_TOGGLE_LABEL}
              className="-ml-2 size-11 md:size-9 @max-[18rem]/header:size-[max(2.25rem,44px)]"
            />
          </TooltipTrigger>
          <TooltipContent>{MENU_TOGGLE_LABEL}</TooltipContent>
        </Tooltip>
        <div className="flex min-w-0 items-center @max-[18rem]/header:order-last @max-[18rem]/header:w-full">{companySwitcher}</div>
        <div className="ml-auto flex items-center @max-[18rem]/header:*:size-[max(2.25rem,44px)]!">{userMenu}</div>
      </div>
    </header>
  );
}
