export const SIGN_IN_PATH = "/entrar";
export const PUBLIC_PATHS = ["/entrar", "/cadastro", "/confirmar"] as const;

export type SignInReason = "sessao" | "conta-removida";

const UNSAFE_CHARACTERS = /[\u0000-\u001f\u007f\\]/;

export function isPublicPath(pathname: string): boolean {
  return PUBLIC_PATHS.some(
    (path) => pathname === path || pathname.startsWith(`${path}/`),
  );
}

export function safeReturnPath(value: string | null | undefined): string | null {
  if (!value) return null;
  if (!value.startsWith("/") || value.startsWith("//")) return null;
  if (UNSAFE_CHARACTERS.test(value)) return null;
  return value;
}

export function signInHref(
  returnPath: string | null | undefined,
  reason?: SignInReason,
): string {
  const params = new URLSearchParams();
  const safePath = safeReturnPath(returnPath);
  if (safePath && safePath !== "/") params.set("retorno", safePath);
  if (reason) params.set("motivo", reason);
  const query = params.toString();
  return query ? `${SIGN_IN_PATH}?${query}` : SIGN_IN_PATH;
}

export function sessionLostHref(location: {
  pathname: string;
  search: string;
}): string | null {
  if (isPublicPath(location.pathname)) return null;
  return signInHref(`${location.pathname}${location.search}`, "sessao");
}

export function withReturnPath(path: string, returnPath: string | null | undefined): string {
  const safePath = safeReturnPath(returnPath);
  if (!safePath || safePath === "/") return path;
  return `${path}?${new URLSearchParams({ retorno: safePath }).toString()}`;
}
