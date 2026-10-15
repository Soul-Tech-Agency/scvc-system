"use client";

import { ChevronDown, LogOut, MonitorSmartphone, UserRound } from "lucide-react";
import Link from "next/link";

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
import { PROFILE_PATH, SESSIONS_PATH } from "@/lib/routes";

const ITEM_CLASSES = "max-md:min-h-11";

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

export function UserMenu({
  name,
  email,
  onSignOut,
}: {
  name: string;
  email: string;
  onSignOut: () => void;
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="ghost" className="gap-2 px-1.5 max-md:size-11 max-md:p-0">
          <Avatar aria-hidden="true">
            <AvatarFallback className="bg-secondary text-secondary-foreground">
              {initialsOf(name)}
            </AvatarFallback>
          </Avatar>
          <span className="max-w-40 truncate max-md:sr-only">{firstNameOf(name)}</span>
          <ChevronDown aria-hidden="true" className="text-muted-foreground max-md:hidden" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-64">
        <DropdownMenuLabel className="flex flex-col gap-0.5 text-sm font-normal">
          <span className="truncate font-medium text-foreground">{name}</span>
          <span className="truncate text-muted-foreground">{email}</span>
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuItem asChild className={ITEM_CLASSES}>
            <Link href={PROFILE_PATH}>
              <UserRound aria-hidden="true" />
              Meu perfil
            </Link>
          </DropdownMenuItem>
          <DropdownMenuItem asChild className={ITEM_CLASSES}>
            <Link href={SESSIONS_PATH}>
              <MonitorSmartphone aria-hidden="true" />
              Minhas sessões
            </Link>
          </DropdownMenuItem>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={onSignOut} className={ITEM_CLASSES}>
          <LogOut aria-hidden="true" />
          Sair
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
