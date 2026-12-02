import { afterEach, describe, expect, it, vi } from "vitest";

import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  registerCompanyOnceConfirmed,
  removeCompany,
  removeMember,
  updateCompany,
} from "./companies";

const body = { name: "Fazenda Santa Luzia", document: "52998224725", kind: "farm" } as const;

describe("party companies api", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("creates a company (201)", async () => {
    server.use(
      http.post("/companies", ({ response }) => response(201).json({ data: aCompany({ name: body.name }) })),
    );

    await expect(registerCompanyOnceConfirmed(body)).resolves.toMatchObject({ name: body.name });
  });

  it("retries about 200 ms apart while a just-confirmed account still gets a 403", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const times: number[] = [];
    server.use(
      http.post("/companies", ({ response }) => {
        times.push(Date.now());
        return times.length < 4
          ? response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."))
          : response(201).json({ data: aCompany() });
      }),
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    );

    const created = registerCompanyOnceConfirmed(body);
    await vi.advanceTimersByTimeAsync(1_000);

    await expect(created).resolves.toMatchObject({ name: "Cerealista Boa Safra" });
    expect(times).toHaveLength(4);
    for (let index = 1; index < times.length; index += 1) {
      expect(times[index] - times[index - 1]).toBeGreaterThanOrEqual(200);
    }
  });

  it("gives up with the 403 after 5 retries", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."));
      }),
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    );

    const created = registerCompanyOnceConfirmed(body);
    const outcome = expect(created).rejects.toMatchObject({ status: 403, code: "forbidden" });
    await vi.advanceTimersByTimeAsync(1_200);

    await outcome;
    expect(attempts).toBe(6);
  });

  it("keeps the 403 at once when the account is still not confirmed", async () => {
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."));
      }),
      http.get("/me", ({ response }) => response(200).json({ data: aUser({ confirmed_at: null }) })),
    );

    await expect(registerCompanyOnceConfirmed(body)).rejects.toMatchObject({ status: 403 });
    expect(attempts).toBe(1);
  });

  it("does not retry a duplicate document", async () => {
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return response(409).json(
          errorBody("company_document_in_use", "Já existe uma companhia com este CPF ou CNPJ."),
        );
      }),
    );

    await expect(registerCompanyOnceConfirmed(body)).rejects.toMatchObject({
      code: "company_document_in_use",
    });
    expect(attempts).toBe(1);
  });

  it("renames and removes the company it is given, in X-Company-Id", async () => {
    const headers: (string | null)[] = [];
    server.use(
      http.patch("/company", async ({ request, response }) => {
        headers.push(request.headers.get("X-Company-Id"));
        expect(await request.json()).toEqual({ name: "Novo nome" });
        return response(200).json({ data: aCompany({ name: "Novo nome" }) });
      }),
      http.delete("/company", ({ request, response }) => {
        headers.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: aCompany() });
      }),
      http.delete("/members/{id}", ({ request, params, response }) => {
        headers.push(`${request.headers.get("X-Company-Id")}:${params.id}`);
        return response(200).json({
          data: {
            id: "m1",
            user_id: "u1",
            role: "restricted",
            permissions: [], effective_permissions: [],
            created_at: "2026-10-10T11:00:00Z",
            deleted_at: "2026-10-15T11:00:00Z",
          },
        });
      }),
    );

    await updateCompany("c1", { name: "Novo nome" });
    await removeCompany("c1");
    await removeMember("c1", "m1");

    expect(headers).toEqual(["c1", "c1", "c1:m1"]);
  });
});
