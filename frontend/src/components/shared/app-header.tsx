"use client";

import { useEffect, useRef, type ReactNode, type RefObject } from "react";

import { SidebarTrigger, useSidebar } from "@/components/ui/sidebar";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";

const MENU_TOGGLE_LABEL = "Abrir ou fechar o menu";

function useFocusBackWhenMenuCloses(opener: RefObject<HTMLButtonElement | null>) {
  const { openMobile } = useSidebar();
  const wasOpen = useRef(false);

  useEffect(() => {
    if (openMobile) {
      wasOpen.current = true;
      return;
    }
    if (!wasOpen.current) return;
    wasOpen.current = false;
    opener.current?.focus();
  }, [openMobile, opener]);
}

export function AppHeader({
  companySwitcher,
  userMenu,
}: {
  companySwitcher?: ReactNode;
  userMenu?: ReactNode;
}) {
  const opener = useRef<HTMLButtonElement>(null);
  useFocusBackWhenMenuCloses(opener);

  return (
    <header className="@container/header sticky top-0 z-10 flex h-14 shrink-0 items-center gap-2 border-b bg-background px-4 md:px-6 print:hidden">
      <Tooltip>
        <TooltipTrigger asChild>
          <SidebarTrigger
            ref={opener}
            aria-label={MENU_TOGGLE_LABEL}
            className="-ml-2 size-11 md:size-9"
          />
        </TooltipTrigger>
        <TooltipContent>{MENU_TOGGLE_LABEL}</TooltipContent>
      </Tooltip>
      <div className="flex min-w-0 items-center">{companySwitcher}</div>
      <div className="ml-auto flex items-center">{userMenu}</div>
    </header>
  );
}
