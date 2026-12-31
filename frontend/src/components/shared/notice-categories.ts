import { CalendarCheck, CalendarClock, FileSignature, FileText, ListChecks, Scale, ShoppingCart, Ticket, Tractor, Wallet, Warehouse, type LucideIcon } from "lucide-react";

type CategoryLook = { name: string; short: string; icon: LucideIcon; card: string; accent: string };

export const NOTICE_CATEGORIES = {
  scale: { name: "Balança", short: "Balança", icon: Scale, card: "bg-success-soft", accent: "text-success" },
  tickets: { name: "Tickets", short: "Tickets", icon: Ticket, card: "bg-warning-soft", accent: "text-warning" },
  stock: { name: "Estoque", short: "Estoque", icon: Warehouse, card: "bg-warning-soft", accent: "text-warning" },
  farm: { name: "Fazenda", short: "Fazenda", icon: Tractor, card: "bg-info-soft", accent: "text-info" },
  invoices: { name: "Notas fiscais", short: "Notas", icon: FileText, card: "bg-info-soft", accent: "text-info" },
  purchases: { name: "Compras", short: "Compras", icon: ShoppingCart, card: "bg-secondary", accent: "text-secondary-foreground" },
  closing: { name: "Fechamento", short: "Fechamento", icon: CalendarCheck, card: "bg-warning-soft", accent: "text-warning" },
  contracts: { name: "Contratos", short: "Contratos", icon: FileSignature, card: "bg-info-soft", accent: "text-info" },
  time_clock: { name: "Ponto", short: "Ponto", icon: CalendarClock, card: "bg-muted", accent: "text-muted-foreground" },
  finance: { name: "Financeiro", short: "Financeiro", icon: Wallet, card: "bg-success-soft", accent: "text-success" },
  tasks: { name: "Tarefas", short: "Tarefas", icon: ListChecks, card: "bg-info-soft", accent: "text-info" },
} as const satisfies Record<string, CategoryLook>;

export type NoticeCategory = keyof typeof NOTICE_CATEGORIES;
