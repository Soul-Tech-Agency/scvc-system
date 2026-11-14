import type { Request } from "@playwright/test";

import { aPartner, anIncompletePartner, pageOf } from "@/test/factories";

import { signedIn, type Handlers } from "./support/mock-api";

export const TOAST_TEXT = "Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone.";
export const KIND_ERROR = "Informe se é pessoa física ou jurídica.";
export const DUPLICATE_TITLE = "Já existe um parceiro com este nome. Continuar?";
export const DOCUMENT_LABEL = "CPF ou CNPJ (opcional)";

export const maria = anIncompletePartner({
  id: "p-maria",
  name: "Maria Sem Documento",
  types: ["producer"],
  person_kind: "individual",
});
export const semFone = aPartner({ id: "p-nophone", name: "Pedro Sem Telefone", phone: null });
export const semDocumento = aPartner({
  id: "p-nodoc",
  name: "Ana Sem Documento Com Fone",
  document: null,
  person_kind: "company",
});
export const completo = aPartner({ id: "p-ok", name: "Completo Ltda" });

export type PartnersWorld = { handlers: Handlers; searches: URLSearchParams[]; created: unknown[]; patched: unknown[] };

function plain(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase().replace(/\s+/g, " ").trim();
}

export function partnersWorld(
  initial = [maria, semFone, semDocumento, completo],
  base: Handlers = signedIn(),
): PartnersWorld {
  let partners = [...initial];
  const searches: URLSearchParams[] = [];
  const created: unknown[] = [];
  const patched: unknown[] = [];
  const handlers: Handlers = {
    ...base,
    "GET /partners": (request: Request) => {
      const query = new URL(request.url()).searchParams;
      searches.push(query);
      const search = plain(query.get("search") ?? "");
      let rows = partners.filter((partner) => plain(partner.name).includes(search));
      if (query.get("incomplete") === "true") rows = rows.filter((partner) => partner.incomplete);
      const perPage = Number(query.get("per_page") ?? 20);
      return { status: 200, body: { data: rows.slice(0, perPage), meta: { page: 1, per_page: perPage, total: rows.length } } };
    },
    "GET /partners/*": (_request, [id]) => {
      const partner = partners.find((each) => each.id === id);
      return partner
        ? { status: 200, body: { data: partner } }
        : { status: 404, body: { error: { code: "not_found", message: "Registro não encontrado.", field: null } } };
    },
    "POST /partners": async (request) => {
      const body = request.postDataJSON() as { name: string; document?: string; person_kind?: "individual" | "company"; types: never[] };
      created.push(body);
      const partner = aPartner({
        id: `p-new-${created.length}`,
        name: body.name,
        document: body.document ?? null,
        phone: null,
        types: body.types,
        ...(body.person_kind ? { person_kind: body.person_kind } : {}),
      });
      partners = [partner, ...partners];
      return { status: 201, body: { data: partner } };
    },
    "PATCH /partners/*": (request, [id]) => {
      patched.push(request.postDataJSON());
      return { status: 200, body: { data: partners.find((each) => each.id === id) ?? maria } };
    },
  };
  return { handlers, searches, created, patched };
}

export { pageOf };
