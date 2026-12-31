"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect } from "react";

import { Brand } from "@/components/shared/brand-mark";
import { useShellNavigation } from "@/components/shared/use-shell-navigation";
import { Badge } from "@/components/ui/badge";
import {
  Sidebar,
  SidebarContent,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  useSidebar,
} from "@/components/ui/sidebar";
import { MY_TASKS_HREF, NAV_ITEMS, type CompanyKind, type NavItem } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { SCALE_REVIEW_HREF, scaleReviewCountLabel } from "@/lib/records/scale-review-summary";
import { needYouText } from "@/lib/records/task-notice";

const MENU_BUTTON_CLASSES =
  "relative max-md:h-11 [&_svg]:size-5 group-data-[collapsible=icon]:p-1.5! data-active:before:absolute data-active:before:inset-y-0 data-active:before:left-0 data-active:before:w-1 data-active:before:bg-sidebar-primary forced-colors:data-active:before:bg-[Highlight] data-[active=true]:font-semibold";

export function AppSidebar({
  kind,
  membership,
  items = NAV_ITEMS,
}: {
  kind: CompanyKind;
  membership: Membership;
  items?: readonly NavItem[];
}) {
  const { isMobile, setOpenMobile } = useSidebar();
  const pathname = usePathname();
  const { sections, activeHref, reviewCount, taskCount } = useShellNavigation(kind, membership, items);

  useEffect(() => setOpenMobile(false), [pathname, setOpenMobile]);

  const closeOnMobile = () => {
    if (isMobile) setOpenMobile(false);
  };

  return (
    <Sidebar collapsible="icon" className="data-[side=left]:left-[env(safe-area-inset-left)]">
      <nav aria-label="Menu principal" className="flex min-h-0 flex-1 flex-col">
        <SidebarHeader className="h-14 justify-center border-b border-sidebar-border">
          <Brand
            className="px-0.5"
            nameClassName="group-data-[collapsible=icon]:hidden"
          />
        </SidebarHeader>
        <SidebarContent className="gap-0">
          {sections.map((section) => {
            const labelId = `menu-${section.id}`;
            return (
              <SidebarGroup key={section.id}>
                <SidebarGroupLabel id={labelId} className="text-muted-foreground group-data-[collapsible=icon]:pointer-events-none">
                  {section.label}
                </SidebarGroupLabel>
                <SidebarGroupContent>
                  <SidebarMenu aria-labelledby={labelId}>
                    {section.items.map((item) => {
                      const isActive = item.href === activeHref;
                      const Icon = item.icon;
                      const isMyTasks = item.href === MY_TASKS_HREF;
                      const count = isMyTasks ? taskCount : item.href === SCALE_REVIEW_HREF ? reviewCount : 0;
                      return (
                        <SidebarMenuItem key={item.href}>
                          <SidebarMenuButton
                            asChild
                            isActive={isActive}
                            tooltip={item.label}
                            className={MENU_BUTTON_CLASSES}
                          >
                            <Link
                              href={item.href}
                              aria-current={isActive ? "page" : undefined}
                              onClick={closeOnMobile}
                            >
                              <Icon aria-hidden="true" />
                              <span>{item.label}</span>
                              {count > 0 ? (
                                <>
                                  <span className="sr-only">, {isMyTasks ? needYouText(count) : `${count} para revisar`}</span>
                                  <span
                                    aria-hidden="true"
                                    data-testid="nav-review-dot"
                                    className="absolute top-1 right-1 hidden size-2 rounded-full bg-sidebar-primary group-data-[collapsible=icon]:block"
                                  />
                                </>
                              ) : null}
                            </Link>
                          </SidebarMenuButton>
                          {count > 0 ? (
                            <SidebarMenuBadge aria-hidden="true">
                              <Badge variant="outline">{scaleReviewCountLabel(count)}</Badge>
                            </SidebarMenuBadge>
                          ) : null}
                        </SidebarMenuItem>
                      );
                    })}
                  </SidebarMenu>
                </SidebarGroupContent>
              </SidebarGroup>
            );
          })}
        </SidebarContent>
      </nav>
    </Sidebar>
  );
}
