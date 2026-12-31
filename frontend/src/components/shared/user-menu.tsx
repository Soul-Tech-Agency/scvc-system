"use client";

import { ChevronDown, Download, LogOut, MonitorSmartphone, Scale, UserRound } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { maskPhone } from "@/lib/masks";
import { COMPANY_EXPORTS_PATH, LICENSES_PATH, PROFILE_PATH, SESSIONS_PATH } from "@/lib/routes";

const ITEM_CLASSES = "max-md:min-h-11";
export const EXPORTS_LABEL = "Dados exportados";
export const LICENSES_LABEL = "Licenças de terceiros";

export function initialsOf(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return "";
  const first = words[0].charAt(0);
  const last = words.length > 1 ? words[words.length - 1].charAt(0) : "";
  return `${first}${last}`.toLocaleUpperCase("pt-BR");
}

export function firstNameOf(name: string): string {
  return name.trim().split(/\s+/)[0] ?? "";
}

export function accountContactOf(email: string | null, phone: string | null | undefined): string {
  if (email) return email;
  return phone ? maskPhone(phone) : "";
}

export function UserMenu({
  name,
  email,
  phone,
  onSignOut,
  showExports = false,
}: {
  name: string;
  email: string | null;
  phone?: string | null;
  onSignOut: () => void;
  showExports?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const contact = accountContactOf(email, phone);
  const close = () => setOpen(false);
  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="ghost" className="gap-2 px-1.5 max-md:size-11 max-md:p-0">
          <Avatar aria-hidden="true">
            <AvatarFallback className="bg-secondary text-secondary-foreground">
              {initialsOf(name)}
            </AvatarFallback>
          </Avatar>
          <span className="max-w-40 truncate max-md:sr-only @max-[32rem]/header:sr-only">{firstNameOf(name)}</span>
          <ChevronDown aria-hidden="true" className="text-muted-foreground max-md:hidden @max-[32rem]/header:hidden" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-64">
        <DropdownMenuLabel className="flex flex-col gap-0.5 text-sm font-normal">
          <span className="truncate font-medium text-foreground">{name}</span>
          {contact ? <span className="truncate text-muted-foreground">{contact}</span> : null}
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuItem asChild className={ITEM_CLASSES}>
            <Link href={PROFILE_PATH} onClick={close}>
              <UserRound aria-hidden="true" />
              Meu perfil
            </Link>
          </DropdownMenuItem>
          <DropdownMenuItem asChild className={ITEM_CLASSES}>
            <Link href={SESSIONS_PATH} onClick={close}>
              <MonitorSmartphone aria-hidden="true" />
              Minhas sessões
            </Link>
          </DropdownMenuItem>
          {showExports ? (
            <DropdownMenuItem asChild className={ITEM_CLASSES}>
              <Link href={COMPANY_EXPORTS_PATH} onClick={close}>
                <Download aria-hidden="true" />
                {EXPORTS_LABEL}
              </Link>
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem asChild className={ITEM_CLASSES}>
          <Link href={LICENSES_PATH} onClick={close}>
            <Scale aria-hidden="true" />
            {LICENSES_LABEL}
          </Link>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={onSignOut} className={ITEM_CLASSES}>
          <LogOut aria-hidden="true" />
          Sair
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
