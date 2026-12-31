import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { FINANCE_SCOPE } from "@/lib/records/finance-keys";
import { fiscalProfileKeys } from "@/lib/records/fiscal-profile";
import { invoiceKeys } from "@/lib/records/invoices";
import { aCompany, anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import { aFiscalProfile, aProductTax, aPurchase, aSale, aTaxRule, cooperative } from "../test/factories";
import { useFiscalProfile, useSetCertificate, useSetEnvironment, useUpdateFiscalProfile } from "./fiscal-profile";
import {
  attachFormData,
  useAttachInvoice,
  useAttentionCount,
  useCancelInvoice,
  useInvoices,
  useRemoveInvoice,
  useRetryInvoice,
  useUpdateInvoice,
} from "./invoices";
import { fetchOperation, fetchRecentOperations, useSaleBuyer } from "./operations";
import { usePartnerTaxProfiles, useUpdatePartnerTaxProfile } from "./partner-tax-profiles";
import { fetchAllProductTaxes, fetchProductCatalog, useUpdateProductTax } from "./product-taxes";
import { taxProfileKeys, useRegisterTaxProfile, useRemoveTaxProfile, useRenameTaxProfile, useTaxProfiles } from "./tax-profiles";
import { taxRuleKeys, useRegisterTaxRule, useRemoveTaxRule, useTaxRule, useTaxRules, useUpdateTaxRule } from "./tax-rules";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

function setup(membership = restrictedTo("sale:read")) {
  const queryClient = createTestQueryClient();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>
      <ActiveCompanyProvider value={{ company: aCompany(), membership }}>{children}</ActiveCompanyProvider>
    </QueryClientProvider>
  );
  return { queryClient, wrapper };
}

describe("fiscal profile hooks", () => {
  it("reads the profile and keeps a 404 as an error", async () => {
    const { wrapper } = setup();
    const query = renderHook(() => useFiscalProfile(), { wrapper });

    await waitFor(() => expect(query.result.current.isError).toBe(true));
    expect(query.result.current.error).toMatchObject({ status: 404 });
  });

  it("puts the saved profile in the shell's cache", async () => {
    const saved = aFiscalProfile({ legal_name: "Nova Razão" });
    server.use(
      http.patch("/fiscal-profile", ({ response }) => response(200).json({ data: saved })),
      http.get("/fiscal-profile", ({ response }) => response(200).json({ data: saved })),
    );
    const { wrapper, queryClient } = setup();
    const mutation = renderHook(() => useUpdateFiscalProfile(), { wrapper });

    await act(() => mutation.result.current.mutateAsync({ legal_name: "Nova Razão" }));

    expect(queryClient.getQueryData(fiscalProfileKeys.detail())).toEqual(saved);
  });

  it("sends the certificate as multipart with exactly file and password", async () => {
    const parts: string[] = [];
    server.use(
      http.post("/fiscal-profile/certificate", async ({ request, response }) => {
        const form = await request.formData();
        form.forEach((_value, key) => parts.push(key));
        return response(200).json({ data: aFiscalProfile() });
      }),
      http.get("/fiscal-profile", ({ response }) => response(200).json({ data: aFiscalProfile() })),
    );
    const { wrapper } = setup();
    const mutation = renderHook(() => useSetCertificate(), { wrapper });

    await act(() => mutation.result.current.mutateAsync({ file: new File(["x"], "c.pfx"), password: "s" }));

    expect(parts).toEqual(["file", "password"]);
  });

  it("moves the environment to production and back", async () => {
    let body: unknown = null;
    server.use(
      http.post("/fiscal-profile/environment", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: aFiscalProfile({ environment: "production" }) });
      }),
      http.get("/fiscal-profile", ({ response }) => response(200).json({ data: aFiscalProfile() })),
    );
    const { wrapper } = setup();
    const mutation = renderHook(() => useSetEnvironment(), { wrapper });

    await act(() => mutation.result.current.mutateAsync("production"));

    expect(body).toEqual({ environment: "production" });

    await act(() => mutation.result.current.mutateAsync("homologation"));

    expect(body).toEqual({ environment: "homologation" });
  });
});

describe("invoice hooks", () => {
  it("lists with the given parameters and counts the attention cases", async () => {
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/invoices", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        queries.push(query);
        return response(200).json({ data: [anInvoice()], meta: { page: 1, per_page: 20, total: 4 } });
      }),
    );
    const { wrapper } = setup();
    const list = renderHook(() => useInvoices({ direction: "issued", from: "2026-10-01" }), { wrapper });
    const count = renderHook(() => useAttentionCount("rejected"), { wrapper });

    await waitFor(() => expect(list.result.current.data?.data).toHaveLength(1));
    await waitFor(() => expect(count.result.current.data).toBe(4));
    expect(queries.some((query) => query.get("from") === "2026-10-01")).toBe(true);
    expect(queries.some((query) => query.get("status") === "rejected" && query.get("per_page") === "1")).toBe(true);
  });

  it("retries, cancels, updates, and removes, reading the notes and the finance screens again each time", async () => {
    const note = anInvoice({ id: "n1" });
    server.use(
      http.post("/invoices/{id}/retry", ({ response }) => response(200).json({ data: note })),
      http.post("/invoices/{id}/cancel", ({ response }) => response(200).json({ data: note })),
      http.patch("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
      http.delete("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
    );
    const { wrapper, queryClient } = setup();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const retry = renderHook(() => useRetryInvoice("n1"), { wrapper });
    const cancel = renderHook(() => useCancelInvoice("n1"), { wrapper });
    const update = renderHook(() => useUpdateInvoice("n1"), { wrapper });
    const remove = renderHook(() => useRemoveInvoice(), { wrapper });

    const expectReadAgain = () => {
      expect(invalidate).toHaveBeenCalledWith({ queryKey: invoiceKeys.lists() });
      expect(invalidate).toHaveBeenCalledWith({ queryKey: [FINANCE_SCOPE] });
      invalidate.mockClear();
    };

    await act(() => retry.result.current.mutateAsync(false));
    expect(queryClient.getQueryData(invoiceKeys.detail("n1"))).toEqual(note);
    expect(queryClient.getQueryState(invoiceKeys.detail("n1"))?.isInvalidated).toBe(true);
    expectReadAgain();
    await act(() => cancel.result.current.mutateAsync("Venda desfeita a pedido do comprador"));
    expectReadAgain();
    await act(() => update.result.current.mutateAsync({ operation: null, operation_id: null }));
    expectReadAgain();
    await act(() => remove.result.current.mutateAsync("n1"));
    expectReadAgain();
    expect(queryClient.getQueryData(invoiceKeys.detail("n1"))).toBeUndefined();
  });

  it("attaches with the files, leaves empty parts out, and reads the finance screens again", async () => {
    const parts: Record<string, string> = {};
    server.use(
      http.post("/invoices", async ({ request, response }) => {
        const form = await request.formData();
        form.forEach((value, key) => {
          parts[key] = typeof value === "string" ? value : "file";
        });
        return response(201).json({ data: anInvoice({ direction: "received", issue: null }), ignored: [], restored: false });
      }),
    );
    const { wrapper, queryClient } = setup();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const attach = renderHook(() => useAttachInvoice(), { wrapper });

    await act(() =>
      attach.result.current.mutateAsync({
        xml: null,
        pdf: new File(["%PDF"], "n.pdf"),
        fields: { kind: "other", access_key: "", number: "1", total: "100" },
      }),
    );

    expect(parts).toEqual({ pdf: "file", kind: "other", number: "1", total: "100" });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: invoiceKeys.lists() });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: [FINANCE_SCOPE] });
    expect([...attachFormData({ xml: null, pdf: null, fields: { series: "" } }).keys()]).toEqual([]);
  });

  it("leaves the note's page to read an attached note, since the answer never says its files", async () => {
    const note = anInvoice({ id: "n1", direction: "received", issue: null });
    const { wrapper, queryClient } = setup();
    const attach = renderHook(() => useAttachInvoice(), { wrapper });
    const parts = { xml: null, pdf: new File(["%PDF"], "n.pdf"), fields: { kind: "other" } };

    for (const data of [{ id: "n1" }, note]) {
      queryClient.setQueryData(invoiceKeys.detail("n1"), note);
      server.use(http.post("/invoices", ({ response }) => response(200).json({ data, ignored: ["fields"], restored: true })));

      const saved = await act(() => attach.result.current.mutateAsync(parts));

      expect(saved).toEqual({ invoice: data, alreadySaved: false, restored: true, ignored: ["fields"] });
      expect(queryClient.getQueryData(invoiceKeys.detail("n1"))).toBeUndefined();
    }
  });
});

describe("tax profile and rule hooks", () => {
  it("reads the profiles and invalidates the profiles, rules, and partners after a change", async () => {
    server.use(
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([cooperative]))),
      http.post("/tax-profiles", ({ response }) => response(201).json({ data: cooperative })),
      http.patch("/tax-profiles/{id}", ({ response }) => response(200).json({ data: cooperative })),
      http.delete("/tax-profiles/{id}", ({ response }) => response(200).json({ data: cooperative })),
    );
    const { wrapper, queryClient } = setup();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const list = renderHook(() => useTaxProfiles(), { wrapper });
    const register = renderHook(() => useRegisterTaxProfile(), { wrapper });
    const rename = renderHook(() => useRenameTaxProfile(cooperative.id), { wrapper });
    const remove = renderHook(() => useRemoveTaxProfile(), { wrapper });

    await waitFor(() => expect(list.result.current.data?.data).toHaveLength(1));
    await act(() => register.result.current.mutateAsync("Cooperativa"));
    await act(() => rename.result.current.mutateAsync("Cooperativas"));
    await act(() => remove.result.current.mutateAsync(cooperative.id));

    expect(invalidate).toHaveBeenCalledWith({ queryKey: taxProfileKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: taxRuleKeys.all });
  });

  it("reads, registers, updates, and removes rules", async () => {
    const rule = aTaxRule();
    let listed = null as URLSearchParams | null;
    server.use(
      http.get("/tax-rules", ({ request, response }) => {
        listed = new URL(request.url).searchParams;
        return response(200).json(pageOf([rule]));
      }),
      http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })),
      http.post("/tax-rules", ({ response }) => response(201).json({ data: rule })),
      http.patch("/tax-rules/{id}", ({ response }) => response(200).json({ data: { ...rule, cfop: "5102" } })),
      http.delete("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })),
    );
    const { wrapper, queryClient } = setup();
    const list = renderHook(() => useTaxRules({ operation: "sale", per_page: 100 }), { wrapper });
    const one = renderHook(() => useTaxRule(rule.id), { wrapper });
    const register = renderHook(() => useRegisterTaxRule(), { wrapper });
    const update = renderHook(() => useUpdateTaxRule(rule.id), { wrapper });
    const remove = renderHook(() => useRemoveTaxRule(), { wrapper });

    await waitFor(() => expect(list.result.current.data?.data).toHaveLength(1));
    await waitFor(() => expect(one.result.current.data?.name).toBe(rule.name));
    expect(listed?.get("operation")).toBe("sale");
    await act(() =>
      register.result.current.mutateAsync({
        name: rule.name,
        operation: "sale",
        profile_id: rule.profile_id,
        destination: "in_state",
        nature: rule.nature ?? "",
        cfop: rule.cfop ?? "",
        taxes: {},
      }),
    );
    await act(() => update.result.current.mutateAsync({ cfop: "5102" }));
    expect(queryClient.getQueryData<typeof rule>(taxRuleKeys.detail(rule.id))?.cfop).toBe("5102");
    await act(() => remove.result.current.mutateAsync(rule.id));
  });
});

describe("partner profile and product tax hooks", () => {
  it("lists and updates a partner's profile", async () => {
    let body: unknown = null;
    server.use(
      http.get("/partner-tax-profiles", ({ response }) => response(200).json(pageOf([]))),
      http.patch("/partner-tax-profiles/{partner_id}", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({
          data: {
            partner_id: "p1",
            partner_name: "Ana",
            partner_document: null,
            state_registration: null,
            profile_id: null,
            profile_name: null,
            source: "derived",
            derived_profile_id: null,
            derived_profile_name: null,
          },
        });
      }),
    );
    const { wrapper } = setup();
    const list = renderHook(() => usePartnerTaxProfiles({ per_page: 100 }), { wrapper });
    const update = renderHook(() => useUpdatePartnerTaxProfile(), { wrapper });

    await waitFor(() => expect(list.result.current.isSuccess).toBe(true));
    await act(() => update.result.current.mutateAsync({ partnerId: "p1", profileId: null }));

    expect(body).toEqual({ profile_id: null });
  });

  it("reads every page of the fiscal data and of the catalogue", async () => {
    const taxes = Array.from({ length: 100 }, (_, index) => aProductTax({ product_id: `t${index}` }));
    server.use(
      http.get("/product-taxes", ({ request, response }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        return response(200).json({
          data: page === 1 ? taxes : [aProductTax({ product_id: "last" })],
          meta: { page, per_page: 100, total: 101 },
        });
      }),
      http.get("/products", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
    );

    expect(await fetchAllProductTaxes()).toHaveLength(101);
    expect(await fetchProductCatalog()).toEqual({ products: [], truncated: false });
  });

  it("adds a product's new fiscal data to the list in the cache", async () => {
    server.use(
      http.patch("/product-taxes/{product_id}", ({ response }) => response(200).json({ data: aProductTax({ product_id: "p9" }) })),
      http.get("/product-taxes", ({ response }) => response(200).json(pageOf([aProductTax({ product_id: "p9" })]))),
    );
    const { wrapper, queryClient } = setup();
    queryClient.setQueryData(["product-taxes", "list"], []);
    const update = renderHook(() => useUpdateProductTax(), { wrapper });

    await act(() => update.result.current.mutateAsync({ productId: "p9", body: { ncm: "12019000", unit: "KG" } }));

    expect(queryClient.getQueryData(["product-taxes", "list"])).toEqual([aProductTax({ product_id: "p9" })]);
  });
});

describe("operation reads", () => {
  it("lists the 50 newest of each kind as options", async () => {
    let asked = null as URLSearchParams | null;
    server.use(
      http.get("/purchases", ({ request, response }) => {
        asked = new URL(request.url).searchParams;
        return response(200).json(pageOf([aPurchase()]));
      }),
      http.get("/sales", ({ response }) => response(200).json(pageOf([aSale()]))),
    );

    expect(await fetchRecentOperations("purchase")).toEqual([
      {
        id: aPurchase().id,
        label: "Compra de Soja · Ana",
        description: `12/10/2026 · ${formatMoney(2_196_000)}`,
        summary: "Compra de Soja · Ana · 12/10/2026",
      },
    ]);
    expect(asked?.get("per_page")).toBe("50");
    expect((await fetchRecentOperations("sale"))[0].label).toBe("Venda de Milho · Empresa B");
  });

  it("offers no canceled or undone operation, and marks the one a note is already linked to", async () => {
    server.use(
      http.get("/purchases", ({ response }) =>
        response(200).json(
          pageOf([aPurchase({ id: "p1", status: "canceled" }), aPurchase({ id: "p2", status: "reverted" }), aPurchase()]),
        ),
      ),
      http.get("/sales", ({ response }) => response(200).json(pageOf([aSale({ status: "canceled" })]))),
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: aPurchase({ status: "canceled" }) })),
      http.get("/sales/{id}", ({ response }) => response(200).json({ data: aSale({ status: "reverted" }) })),
    );

    expect((await fetchRecentOperations("purchase")).map((option) => option.id)).toEqual([aPurchase().id]);
    expect(await fetchRecentOperations("sale")).toEqual([]);
    expect(await fetchOperation("purchase", "p1")).toMatchObject({
      label: "Compra de Soja · Ana · Cancelada",
      summary: "Compra de Soja · Ana · Cancelada · 12/10/2026",
    });
    expect((await fetchOperation("sale", "s1")).label).toBe("Venda de Milho · Empresa B · Desfeita");
  });

  it("reads one operation and the buyer of a sale", async () => {
    server.use(
      http.get("/sales/{id}", ({ response }) => response(200).json({ data: aSale({ buyer_id: "b1" }) })),
      http.get("/purchases/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const { wrapper } = setup();
    const buyer = renderHook(() => useSaleBuyer("s1"), { wrapper });

    await waitFor(() => expect(buyer.result.current.data).toEqual({ id: "b1", name: "Empresa B", ticketId: null }));
    expect((await fetchOperation("sale", "s1")).summary).toBe("Venda de Milho · Empresa B · 12/10/2026");
    await expect(fetchOperation("purchase", "x")).rejects.toMatchObject({ status: 404 });
  });

  it("does not read the sale without sale:read", () => {
    const { wrapper } = setup(restrictedTo("invoice:read"));
    const buyer = renderHook(() => useSaleBuyer("s1"), { wrapper });

    expect(buyer.result.current.fetchStatus).toBe("idle");
  });
});
