import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { someSettings } from "../test/factories";
import { lastQuery, renderPage, serveSettings } from "../test/helpers";
import { FinanceSettingsPage } from "./settings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const FEE = /^Taxa de secagem e limpeza por saca/;
const MARKUP = /^Acréscimo na compra para retirada por saca/;

function capturePatch(reply = someSettings({ withdrawal_markup_per_sack: 1_200 }), inClosedMonths = 0) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/finance/settings", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: reply, meta: { withdrawals_in_closed_months: inClosedMonths } });
    }),
  );
  return bodies;
}

describe("FinanceSettingsPage", () => {
  it("shows the two values to the owner and saves only what changed", async () => {
    serveSettings(someSettings());
    const bodies = capturePatch();
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);

    const fee = await screen.findByRole("textbox", { name: FEE });
    expect(fee).toHaveValue("3,00");
    expect(fee).toHaveAccessibleDescription(
      "Cobrada por saca quando o produtor tira do armazém o grão que é dele. Enquanto não houver taxa, as retiradas ficam esperando. Use R$ 0,00 para não cobrar.",
    );
    expect(screen.getByRole("heading", { level: 2, name: "Taxa de secagem e limpeza" })).toBeInTheDocument();
    expect(screen.queryByText(/ainda não foi definida/)).not.toBeInTheDocument();
    const markup = screen.getByRole("textbox", { name: MARKUP });
    expect(markup).toHaveValue("10,00");
    expect(
      screen.getByText(
        "A mudança vale daqui em diante. As retiradas e as vendas que já têm taxa ou preço não mudam.",
      ),
    ).toBeInTheDocument();

    await userEvent.type(markup, "10000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ withdrawal_markup_per_sack: 10_000 }]);
    await waitFor(() => expect(screen.getByRole("textbox", { name: MARKUP })).toHaveValue("12,00"));
  });

  it("asks for a value when a set fee or the markup is cleared", async () => {
    serveSettings(someSettings());
    const bodies = capturePatch();
    renderPage(<FinanceSettingsPage />);
    await userEvent.clear(await screen.findByRole("textbox", { name: FEE }));
    await userEvent.clear(screen.getByRole("textbox", { name: MARKUP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    expect(await screen.findByText("Informe um valor de R$ 0,00 em diante.")).toBeInTheDocument();
    expect(screen.getByText("Informe o acréscimo. Use R$ 0,00 se não houver.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("confirms before setting the fee for the first time while retiradas wait", async () => {
    const served = serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }), 4);
    const bodies = capturePatch(someSettings());
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);

    expect(
      await screen.findByText(
        "A taxa de secagem e limpeza ainda não foi definida. As retiradas esperam por ela.",
      ),
    ).toBeInTheDocument();
    const fee = screen.getByRole("textbox", { name: FEE });
    expect(fee).toHaveValue("");
    expect(fee).toHaveAttribute("placeholder", "Não definida");
    expect(
      await screen.findByText("4 retiradas estão esperando a taxa. Ao salvar, elas são cobradas com essa taxa."),
    ).toBeInTheDocument();
    expect(lastQuery(served).get("status")).toBe("pending");

    await userEvent.type(fee, "300");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    const dialog = await screen.findByRole("alertdialog", { name: /^Definir a taxa de R\$\s3,00 por saca\?$/ });
    expect(
      within(dialog).getByText(
        "4 retiradas estão sem taxa. Ao definir, cada uma é cobrada com essa taxa e gera uma conta a receber do produtor.",
      ),
    ).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Taxa definida."));
    expect(bodies).toEqual([{ drying_cleaning_fee_per_sack: 300 }]);
    await waitFor(() => expect(screen.getByRole("textbox", { name: FEE })).toHaveValue("3,00"));
  });

  it("sets the fee without a question when no retirada waits", async () => {
    serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }), 0);
    const bodies = capturePatch(someSettings());
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);
    const fee = await screen.findByRole("textbox", { name: /Taxa de secagem e limpeza por saca \(opcional\)/ });
    await userEvent.type(fee, "300");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ drying_cleaning_fee_per_sack: 300 }]);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("says how many retiradas stayed with no fee in a closed month", async () => {
    serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }), 0);
    capturePatch(someSettings(), 2);
    const info = vi.spyOn(notify, "info");
    renderPage(<FinanceSettingsPage />);
    await userEvent.type(await screen.findByRole("textbox", { name: FEE }), "300");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith(
        "2 retiradas continuam sem taxa (mês fechado: reabra para calcular). Depois de reabrir, use Definir taxa em cada retirada.",
        { duration: 10_000 },
      ),
    );
  });

  it("saves when the answer has no count of closed months yet", async () => {
    serveSettings(someSettings());
    server.use(
      http.patch("/finance/settings", ({ response }) => response.untyped(HttpResponse.json({ data: someSettings() }))),
    );
    const success = vi.spyOn(notify, "success");
    const info = vi.spyOn(notify, "info");
    renderPage(<FinanceSettingsPage />);
    await userEvent.type(await screen.findByRole("textbox", { name: MARKUP }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(info).not.toHaveBeenCalled();
  });

  it("says nothing about waiting retiradas when none waits", async () => {
    const served = serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }), 0);
    renderPage(<FinanceSettingsPage />);
    expect(await screen.findByRole("textbox", { name: FEE })).toBeInTheDocument();
    await waitFor(() => expect(served.queries).toHaveLength(1));
    expect(screen.queryByText(/esperando a taxa/)).not.toBeInTheDocument();
    expect(screen.queryByText("As retiradas que estão esperando serão cobradas com essa taxa.")).not.toBeInTheDocument();
  });

  it("shows the values as text to a member who is not an owner", async () => {
    serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }));
    renderPage(<FinanceSettingsPage />, { membership: restrictedTo("sale:read") });
    expect(
      await screen.findByText("Você pode ver estes valores, mas só um dono da companhia pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.getByText("Não definida")).toBeInTheDocument();
    expect(screen.getByText("R$ 10,00 por saca")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar retirada" })).not.toBeInTheDocument();
  });

  it("reads the settings again after a conflict", async () => {
    let reads = 0;
    server.use(
      http.get("/finance/settings", ({ response }) => {
        reads += 1;
        return response(200).json({
          data: someSettings({ withdrawal_markup_per_sack: reads === 1 ? 1_000 : 1_500 }),
        });
      }),
      http.patch("/finance/settings", ({ response }) =>
        response(409).json(errorBody("conflict", "Os dados mudaram enquanto você editava. Tente de novo.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<FinanceSettingsPage />);
    await userEvent.type(await screen.findByRole("textbox", { name: MARKUP }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Os dados mudaram enquanto você editava. Tente de novo."),
    );
    await waitFor(() => expect(screen.getByRole("textbox", { name: MARKUP })).toHaveValue("15,00"));
  });

  it("shows the API's message with a retry when the read fails", async () => {
    server.use(
      http.get("/finance/settings", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<FinanceSettingsPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Configurações do financeiro" })).toBeInTheDocument();
  });
});
