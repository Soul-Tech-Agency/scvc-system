"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

import { Brand } from "@/components/shared/brand-mark";
import {
  Sidebar,
  SidebarContent,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  useSidebar,
} from "@/components/ui/sidebar";
import {
  isActiveHref,
  visibleNavigation,
  type CompanyKind,
} from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";

const MENU_BUTTON_CLASSES =
  "relative max-md:h-11 [&_svg]:size-5 group-data-[collapsible=icon]:p-1.5! data-active:before:absolute data-active:before:inset-y-0 data-active:before:left-0 data-active:before:w-1 data-active:before:bg-sidebar-primary data-[active=true]:font-semibold";

export function AppSidebar({
  kind,
  membership,
}: {
  kind: CompanyKind;
  membership: Membership;
}) {
  const pathname = usePathname();
  const { isMobile, setOpenMobile } = useSidebar();
  const sections = visibleNavigation(kind, membership);

  const closeOnMobile = () => {
    if (isMobile) setOpenMobile(false);
  };

  return (
    <Sidebar collapsible="icon">
      <nav aria-label="Menu principal" className="flex min-h-0 flex-1 flex-col">
        <SidebarHeader className="h-14 justify-center border-b border-sidebar-border">
          <Brand
            className="px-0.5"
            nameClassName="group-data-[collapsible=icon]:hidden"
          />
        </SidebarHeader>
        <SidebarContent>
          {sections.map((section) => {
            const labelId = `menu-${section.id}`;
            return (
              <SidebarGroup key={section.id}>
                <SidebarGroupLabel id={labelId} className="text-muted-foreground">
                  {section.label}
                </SidebarGroupLabel>
                <SidebarGroupContent>
                  <SidebarMenu aria-labelledby={labelId}>
                    {section.items.map((item) => {
                      const isActive = isActiveHref(pathname, item.href);
                      const Icon = item.icon;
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
                            </Link>
                          </SidebarMenuButton>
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
