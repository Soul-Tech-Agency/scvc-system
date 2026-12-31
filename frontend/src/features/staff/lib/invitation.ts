import { normalizePhone } from "@/lib/masks";

import { firstName } from "./labels";

export const SIGN_UP_PATH = "/cadastro";

export function signUpAddress(): string {
  return `${window.location.origin}${SIGN_UP_PATH}`;
}

export function whatsAppLink(phone: string, text: string): string {
  return `https://wa.me/55${normalizePhone(phone)}?text=${encodeURIComponent(text)}`;
}

function withNinthDigit(phone: string | null): string | null {
  return phone && /^\+55\d{2}[6-9]\d{7}$/.test(phone) ? `${phone.slice(0, 5)}9${phone.slice(5)}` : phone;
}

export function isSamePhone(one: string | null, other: string | null): boolean {
  return withNinthDigit(one) === withNinthDigit(other);
}

export function invitationHref(phone: string, name: string, company: string, address: string): string {
  return whatsAppLink(
    phone,
    `Olá, ${firstName(name)}! Para bater o ponto da ${company} no celular, abra ${address}, toque em “Criar conta” e use este número. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim. Quando terminar, me avise.`,
  );
}
