import { normalizePhone } from "@/lib/masks";

import { firstName } from "./labels";

export const SIGN_UP_PATH = "/cadastro";

export function signUpAddress(): string {
  return `${window.location.origin}${SIGN_UP_PATH}`;
}

export function whatsAppLink(phone: string, text: string): string {
  return `https://wa.me/55${normalizePhone(phone)}?text=${encodeURIComponent(text)}`;
}

export function invitationHref(phone: string, name: string, company: string, address: string): string {
  return whatsAppLink(
    phone,
    `Olá, ${firstName(name)}! Para bater o ponto da ${company} no celular, abra ${address}, toque em «Criar conta» e use este número. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim. Quando terminar, me avise.`,
  );
}
