import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { KindGate } from "@/components/shared/kind-gate";
import { companyKeys } from "@/lib/account/keys";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { fakeNavigation } from "@/test/browser-navigation";
import { aCompany, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import { grainDebtKeys } from "../api/grain-debts";
import { residueSettingKeys, type ResidueSetting, type ResidueSettingItem } from "../api/residue-settings";
import { GRAIN_DEBTS_PATH } from "../lib/grain-debts";
import { apiError } from "../test/grain-debts";
import { renderPage, serveProducts } from "../test/helpers";
import { ResidueSettingsPage } from "./residue-settings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const flag = vi.hoisted(() => ({ active: false }));
vi.mock("../lib/residue-posting", () => ({
  get RESIDUE_POSTING_ACTIVE() {
    return flag.active;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const NO_PRODUCT = "Sem produto, o resíduo deste grão não é lançado.";
const NOT_POSTED = "O resíduo ainda não entra no estoque. A escolha fica guardada para quando começar.";
const CONFLICT = "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";
const NOT_AVAILABLE = "Esta área não existe para a sua companhia";
const FORBIDDEN = "Sem permissão para ver esta página";

const PRODUCTS = [
  aProduct({ id: "soja", name: "Soja" }),
  aProduct({ id: "residuo", name: "Resíduo de Milho", category: "animal_feed", subcategory: "cracked_corn" }),
  aProduct({ id: "farelo", name: "Farelo", category: "animal_feed", subcategory: "soybean_meal" }),
  aProduct({ id: "diesel", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" }),
];

const corn: ResidueSetting = {
  grain_product_id: "milho",
  grain_product_name: "Milho",
  residue_product_id: "residuo",
  residue_product_name: "Resíduo de Milho",
};
const soybean: ResidueSetting = {
  grain_product_id: "soja",
  grain_product_name: "Soja",
  residue_product_id: null,
  residue_product_name: null,
};

function serve(rows: ResidueSetting[] = [corn, soybean]) {
  const served = {
    rows,
    reads: 0,
    sent: [] as ResidueSettingItem[][],
    refusal: null as (() => Response) | null,
  };
  serveProducts((query) =>
    PRODUCTS.filter((product) => product.name.toLowerCase().includes((query.get("search") ?? "").toLowerCase())),
  );
  server.use(
    http.get("/products/{id}", ({ params, response }) => {
      const product = PRODUCTS.find((each) => each.id === params.id);
      return product
        ? response(200).json({ data: product })
        : response.untyped(apiError(404, "not_found", "Registro não encontrado."));
    }),
    http.get("/residue-settings", ({ response }) => {
      served.reads += 1;
      return response(200).json({ data: served.rows });
    }),
    http.put("/residue-settings", async ({ request, response }) => {
      const items = await request.json();
      served.sent.push(items);
      if (served.refusal) return response.untyped(served.refusal());
      served.rows = served.rows.map((row) => {
        const item = items.find((each) => each.grain_product_id === row.grain_product_id);
        if (!item) return row;
        const product = PRODUCTS.find((each) => each.id === item.residue_product_id);
        return { ...row, residue_product_id: item.residue_product_id, residue_product_name: product?.name ?? null };
      });
      return response(200).json({ data: served.rows });
    }),
  );
  return served;
}

const picker = (grain: string) =>
  screen.getByRole("combobox", { name: `Produto do resíduo de ${grain} (opcional)` });
const save = () => screen.getByRole("button", { name: "Salvar" });

async function open(options: Parameters<typeof renderPage>[1] = {}) {
  const page = renderPage(<ResidueSettingsPage />, options);
  await waitFor(() => expect(picker("Milho")).toHaveTextContent("Resíduo de Milho"));
  return page;
}

async function choose(grain: string, product: string) {
  await userEvent.click(picker(grain));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(product) }));
}

describe("ResidueSettingsPage", () => {
  beforeEach(() => {
    resetNavigation();
    flag.active = false;
  });

  it("tells a farm the area does not exist, without asking the API", () => {
    const served = serve();
    renderPage(
      <KindGate href="/estoque/residuo-da-limpeza">
        <ResidueSettingsPage />
      </KindGate>,
      { company: aCompany({ kind: "farm" }) },
    );

    expect(screen.getByRole("heading", { level: 1, name: NOT_AVAILABLE })).toBeInTheDocument();
    expect(served.reads).toBe(0);
  });

  it("is forbidden without product:read, without asking the API", () => {
    const served = serve();
    renderPage(<ResidueSettingsPage />, { membership: restrictedTo("stock_balance:read") });

    expect(screen.getByRole("heading", { level: 1, name: FORBIDDEN })).toBeInTheDocument();
    expect(served.reads).toBe(0);
  });

  it("shows a member the saved choices as text, with nothing to change", async () => {
    serve();
    renderPage(<ResidueSettingsPage />, { membership: restrictedTo("product:read", "product:update") });

    expect(
      await screen.findByText(
        "Você pode ver estes dados, mas não pode alterá-los. Só o dono da companhia pode alterar.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual([
      "Produto do resíduo de Milho",
      "Produto do resíduo de Soja",
    ]);
    expect(screen.getAllByRole("definition").map((value) => value.textContent)).toEqual([
      "Resíduo de Milho",
      "Nenhum: o resíduo deste grão não é lançado.",
    ]);
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.queryByRole("button", { name: "Salvar" })).toBeNull();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith("/estoque/produtos");
  });

  it("says to who chooses and to who reads that the residue isn't posted yet, only while it isn't", async () => {
    serve();
    const { unmount } = await open();
    expect(screen.getByText(NOT_POSTED)).toBeInTheDocument();
    unmount();

    const reader = renderPage(<ResidueSettingsPage />, { membership: restrictedTo("product:read") });
    expect(await screen.findByText("Resíduo de Milho")).toBeInTheDocument();
    expect(screen.getByText(NOT_POSTED)).toBeInTheDocument();
    reader.unmount();

    flag.active = true;
    await open();
    expect(screen.queryByText(NOT_POSTED)).toBeNull();
  });

  it("registers a missing product in another tab, so the choices not saved stay", async () => {
    serve();
    await open();
    await userEvent.click(picker("Soja"));
    await screen.findByRole("option", { name: /Farelo/ });
    await userEvent.keyboard("quirera");

    const link = await screen.findByRole("link", { name: "Cadastrar produto (abre em outra aba)" });
    expect(link).toHaveAttribute("target", "_blank");
  });

  it("offers the owner one field per grain, with no grain and nothing outside kg to choose", async () => {
    serve();
    await open();

    expect(screen.getByText("Na lista só aparecem produtos medidos em quilos que não são grão.")).toBeInTheDocument();

    expect(
      screen.getByText(/^Escolha o produto que recebe o resíduo da limpeza \(quirera\) de cada grão\./),
    ).toHaveTextContent("Escolha um produto só para o resíduo e não troque no meio da safra.");
    expect(screen.getAllByRole("combobox")).toEqual([picker("Milho"), picker("Soja")]);
    expect(picker("Soja")).toHaveAccessibleDescription(NO_PRODUCT);
    expect(save()).toBeDisabled();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(picker("Soja"));
    expect(await screen.findByRole("option", { name: /Farelo/ })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: /Resíduo de Milho/ })).toBeInTheDocument();
    expect(screen.getAllByRole("option")).toHaveLength(2);
  });

  it("saves only the changed grain, with the value it was loaded with", async () => {
    const served = serve();
    const success = vi.spyOn(notify, "success");
    const { queryClient } = await open();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await choose("Milho", "Farelo");
    await userEvent.click(save());

    await waitFor(() => expect(success).toHaveBeenCalledWith("Produto do resíduo salvo."));
    expect(served.sent).toEqual([
      [{ grain_product_id: "milho", residue_product_id: "farelo", expected_residue_product_id: "residuo" }],
    ]);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: grainDebtKeys.lists() });
    await waitFor(() => expect(save()).toBeDisabled());
    expect(picker("Milho")).toHaveTextContent("Farelo");

    await choose("Milho", "Resíduo de Milho");
    await userEvent.click(save());
    await waitFor(() => expect(served.sent).toHaveLength(2));
    expect(served.sent[1]).toEqual([
      { grain_product_id: "milho", residue_product_id: "residuo", expected_residue_product_id: "farelo" },
    ]);
  });

  it("keeps the choice not saved when the report's period changes, and reads the report again after saving", async () => {
    const served = serve();
    const asked: string[] = [];
    server.use(
      http.get("/residue-report", ({ request, response }) => {
        asked.push(new URL(request.url).search);
        return response(200).json({ data: { ever_produced: false, products: [] } });
      }),
    );
    await open();
    await choose("Soja", "Farelo");
    await waitFor(() => expect(asked).toHaveLength(1));
    await userEvent.click(screen.getByRole("button", { name: "Período: Este mês" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Mês passado" }));

    await waitFor(() => expect(asked).toHaveLength(2));
    expect(picker("Soja")).toHaveTextContent("Farelo");
    expect(served.sent).toEqual([]);
    await userEvent.click(save());

    await waitFor(() => expect(asked).toHaveLength(3));
    expect(asked[2]).toBe(asked[1]);
    expect(served.sent).toHaveLength(1);
  });

  it("clears a choice by sending null, and says the residue of that grain is not posted", async () => {
    const served = serve();
    await open();
    expect(screen.getAllByText(NO_PRODUCT)).toHaveLength(1);

    await userEvent.click(screen.getByRole("button", { name: "Limpar produto do resíduo de Milho" }));
    expect(picker("Milho")).toHaveTextContent("Escolha o produto");
    expect(picker("Milho")).toHaveAccessibleDescription(NO_PRODUCT);
    await userEvent.click(save());

    await waitFor(() =>
      expect(served.sent).toEqual([
        [{ grain_product_id: "milho", residue_product_id: null, expected_residue_product_id: "residuo" }],
      ]),
    );
  });

  it("keeps the choice on a conflict, and Atualizar takes what the other person saved", async () => {
    const served = serve();
    await open();
    await choose("Milho", "Farelo");
    served.refusal = () => apiError(409, "conflict", CONFLICT);
    await userEvent.click(save());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(CONFLICT);
    await waitFor(() => expect(save()).toBeEnabled());
    expect(picker("Milho")).toHaveTextContent("Farelo");

    served.refusal = null;
    served.rows = [{ ...corn, residue_product_id: null, residue_product_name: null }, soybean];
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(picker("Milho")).toHaveTextContent("Escolha o produto"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("heading", { level: 1, name: "Resíduo da limpeza" })).toHaveFocus();
    expect(save()).toBeDisabled();

    await choose("Milho", "Farelo");
    await userEvent.click(save());
    await waitFor(() => expect(served.sent).toHaveLength(2));
    expect(served.sent[1]).toEqual([
      { grain_product_id: "milho", residue_product_id: "farelo", expected_residue_product_id: null },
    ]);
  });

  it("keeps the choice and the loaded value when the settings are read again in the background", async () => {
    const served = serve();
    const { queryClient } = await open();
    await choose("Milho", "Farelo");
    served.rows = [{ ...corn, residue_product_id: null, residue_product_name: null }, soybean];
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: residueSettingKeys.all });
    });
    expect(served.reads).toBe(2);
    expect(picker("Milho")).toHaveTextContent("Farelo");
    await userEvent.click(save());

    await waitFor(() =>
      expect(served.sent).toEqual([
        [{ grain_product_id: "milho", residue_product_id: "farelo", expected_residue_product_id: "residuo" }],
      ]),
    );
  });

  it("opens with what is saved now, not with the copy of an earlier visit", async () => {
    const served = serve();
    const queryClient = createTestQueryClient();
    const { unmount } = await open({ queryClient });
    unmount();
    await waitFor(() => expect(queryClient.getQueryData(residueSettingKeys.all)).toBeUndefined());

    served.rows = [{ ...corn, residue_product_id: "farelo", residue_product_name: "Farelo" }, soybean];
    renderPage(<ResidueSettingsPage />, { queryClient });

    await waitFor(() => expect(picker("Milho")).toHaveTextContent("Farelo"));
  });

  it.each([
    { status: 404, code: "not_found", message: "Registro não encontrado.", index: 0 },
    {
      status: 422,
      code: "invalid",
      message: "Só produtos de grão têm produto do resíduo da limpeza.",
      field: "grain_product_id",
      index: 0,
    },
    { status: 422, code: "invalid", message: "Envie de 1 a 100 grãos por vez.", field: "items" },
  ])("shows «$message» above the fields, with Atualizar, and keeps the choice", async (refused) => {
    const { status, code, message, ...extra } = refused;
    const served = serve();
    served.refusal = () => apiError(status, code, message, extra);
    await open();
    await choose("Soja", "Farelo");
    await userEvent.click(save());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    await waitFor(() => expect(save()).toBeEnabled());
    expect(picker("Soja")).toHaveTextContent("Farelo");
  });

  it.each([
    { code: "product_not_in_kilograms", field: null, message: "O produto do resíduo precisa ser medido em quilos." },
    { code: "invalid", field: "residue_product_id", message: "O produto do resíduo não pode ser um produto de grão." },
  ])("puts «$message» under the field of the grain that was sent", async ({ code, field, message }) => {
    const served = serve();
    served.refusal = () => apiError(422, code, message, { field, index: 0 });
    await open();
    await choose("Soja", "Farelo");
    await userEvent.click(save());

    await waitFor(() => expect(picker("Soja")).toHaveAccessibleDescription(message));
    expect(picker("Soja")).toBeInvalid();
    expect(picker("Milho")).toBeValid();
    await waitFor(() => expect(picker("Soja")).toHaveFocus());
    expect(picker("Soja")).toHaveTextContent("Farelo");
    expect(screen.queryByRole("button", { name: "Atualizar" })).toBeNull();
  });

  it("says the area does not exist when the API refuses the company itself", async () => {
    const served = serve();
    served.refusal = () => apiError(404, "not_found", "Registro não encontrado.");
    await open();
    await choose("Soja", "Farelo");
    await userEvent.click(save());

    expect(await screen.findByRole("heading", { level: 1, name: NOT_AVAILABLE })).toBeInTheDocument();
  });

  it("reads the permissions again when saving is no longer allowed", async () => {
    const served = serve();
    served.refusal = () => apiError(403, "forbidden", "Você não tem permissão para esta ação.");
    const failure = vi.spyOn(notify, "error");
    const { queryClient } = await open();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await choose("Soja", "Farelo");
    await userEvent.click(save());

    await waitFor(() => expect(failure).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
    expect(picker("Soja")).toHaveTextContent("Farelo");
  });

  it.each([
    { message: "Requisição inválida.", refusal: () => apiError(400, "bad_request", "Requisição inválida.") },
    {
      message: "Erro interno. Tente novamente.",
      refusal: () => apiError(500, "internal", "Erro interno. Tente novamente."),
    },
    {
      message: "Sem conexão com o servidor. Confira a internet e tente de novo.",
      refusal: () => HttpResponse.error(),
    },
  ])("says «$message» in a toast and keeps the choice", async ({ message, refusal }) => {
    const served = serve();
    served.refusal = refusal;
    const failure = vi.spyOn(notify, "error");
    await open();
    await choose("Soja", "Farelo");
    await userEvent.click(save());

    await waitFor(() => expect(failure).toHaveBeenCalledWith(message));
    expect(picker("Soja")).toHaveTextContent("Farelo");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks for a grain product when there is none, with the link only for who may register one", async () => {
    serve([]);
    const { unmount } = renderPage(<ResidueSettingsPage />);

    expect(await screen.findByRole("heading", { level: 2, name: "Nenhum produto de grão" })).toBeInTheDocument();
    expect(
      screen.getByText("Cadastre um produto de grão, como Milho ou Soja, para escolher o produto do resíduo dele."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar produto" })).toHaveAttribute("href", "/estoque/produtos/novo");
    expect(screen.queryByRole("button", { name: "Salvar" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Movimento do resíduo" })).toBeNull();
    unmount();

    renderPage(<ResidueSettingsPage />, { membership: restrictedTo("product:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Nenhum produto de grão" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar produto" })).toBeNull();
  });

  it("shows the API's message when the reading fails, and tries again", async () => {
    let failing = true;
    serve();
    server.use(
      http.get("/residue-settings", ({ response }) =>
        failing
          ? response.untyped(apiError(500, "internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [corn, soybean] }),
      ),
    );
    renderPage(<ResidueSettingsPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Resíduo da limpeza" })).toBeInTheDocument();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    await waitFor(() => expect(picker("Milho")).toHaveTextContent("Resíduo de Milho"));
  });

  it.each([
    { status: 403, code: "forbidden", title: FORBIDDEN },
    { status: 404, code: "not_found", title: NOT_AVAILABLE },
  ])("shows «$title» when the API answers $status to the reading", async ({ status, code, title }) => {
    serve();
    server.use(http.get("/residue-settings", ({ response }) => response.untyped(apiError(status, code, "Recusado."))));
    renderPage(<ResidueSettingsPage />);

    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
  });

  it("goes back to the products, asking first only when something changed", async () => {
    serve();
    await open();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/estoque/produtos");
    router.push.mockClear();

    await choose("Soja", "Farelo");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
  });

  it("asks before a link or the browser's Back leaves with a choice not saved, and only then", async () => {
    const navigation = fakeNavigation();
    serve();
    await open();
    expect(navigation.back().defaultPrevented).toBe(false);

    await choose("Soja", "Farelo");
    let held: Event | undefined;
    act(() => {
      held = navigation.back();
    });
    expect(held?.defaultPrevented).toBe(true);
    const answer = async (name: string) => {
      const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
      await userEvent.click(within(dialog).getByRole("button", { name }));
    };
    await answer("Continuar editando");
    expect(navigation.traverseTo).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("link", { name: "Ver Dívidas de grão" }));
    await answer("Continuar editando");
    expect(router.push).not.toHaveBeenCalled();
    expect(picker("Soja")).toHaveTextContent("Farelo");

    await userEvent.click(screen.getByRole("link", { name: "Ver Dívidas de grão" }));
    await answer("Descartar");
    await waitFor(() => expect(router.push).toHaveBeenCalledExactlyOnceWith(GRAIN_DEBTS_PATH));
  });

  it("says that it is still saving, not that the choice will be lost, and stops asking once it is saved", async () => {
    serve();
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.put("/residue-settings", async ({ response }) => {
        await held;
        return response(200).json({
          data: [corn, { ...soybean, residue_product_id: "farelo", residue_product_name: "Farelo" }],
        });
      }),
    );
    const saved = vi.spyOn(notify, "success");
    await open();
    await choose("Soja", "Farelo");
    await userEvent.click(save());
    await userEvent.click(screen.getByRole("link", { name: "Ver Dívidas de grão" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Sair antes de terminar de salvar?" });
    expect(dialog).toHaveTextContent("O que você mudou ainda está sendo salvo.");
    expect(dialog).not.toHaveTextContent("perdido");
    answer();

    await waitFor(() => expect(saved).toHaveBeenCalledWith("Produto do resíduo salvo."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("clears, chooses and saves with the keyboard alone", async () => {
    const served = serve();
    const user = userEvent.setup();
    await open();

    await user.tab();
    expect(picker("Milho")).toHaveFocus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Limpar produto do resíduo de Milho" })).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(picker("Milho")).toHaveTextContent("Escolha o produto");
    expect(picker("Milho")).toHaveFocus();

    await user.tab();
    expect(picker("Soja")).toHaveFocus();
    await user.keyboard("{Enter}");
    await screen.findByRole("option", { name: /Farelo/ });
    await user.keyboard("farelo{Enter}");
    await waitFor(() => expect(picker("Soja")).toHaveTextContent("Farelo"));
    expect(served.sent).toEqual([]);

    await waitFor(() => expect(picker("Soja")).toHaveFocus());
    await user.tab();
    await user.tab();
    await user.tab();
    expect(save()).toHaveFocus();
    await user.keyboard("{Enter}");

    await waitFor(() =>
      expect(served.sent).toEqual([
        [
          { grain_product_id: "milho", residue_product_id: null, expected_residue_product_id: "residuo" },
          { grain_product_id: "soja", residue_product_id: "farelo", expected_residue_product_id: null },
        ],
      ]),
    );
  });
});
