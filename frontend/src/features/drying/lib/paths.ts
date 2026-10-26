export const SHIFTS_PATH = "/secagem/turnos";
export const NEW_SHIFT_PATH = "/secagem/turnos/novo";
export const DRYERS_PATH = "/secagem/secadores";
export const SILOS_PATH = "/secagem/silos";
export const COST_PATH = "/secagem/custo";
export const COST_ITEMS_PATH = "/secagem/custo/o-que-entra";
export const CATEGORIES_PATH = "/financeiro/categorias";
export const SETTINGS_PATH = "/financeiro/configuracoes";
export const DISCOUNT_ALIASES_PATH = "/balanca/codigos/descontos";

export function shiftHref(id: string): string {
  return `${SHIFTS_PATH}/${id}`;
}

export function newReadingHref(shiftId: string, time?: string): string {
  const base = `${SHIFTS_PATH}/${shiftId}/leituras/nova`;
  return time ? `${base}?hora=${time}` : base;
}

export function readingHref(shiftId: string, readingId: string): string {
  return `${SHIFTS_PATH}/${shiftId}/leituras/${readingId}`;
}

export function dryerShiftsHref(dryerId: string): string {
  return `${SHIFTS_PATH}?secador=${dryerId}&periodo=todos`;
}

export function auditHref(entity: string, id: string): string {
  return `/auditoria/alteracoes?entidade=${entity}&registro=${id}`;
}
