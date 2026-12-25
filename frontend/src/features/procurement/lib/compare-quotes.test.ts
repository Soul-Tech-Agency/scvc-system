import { describe, expect, it } from "vitest";

import { aQuote, CAMERA_QUOTES } from "../test/factories";
import { compareQuotes, modelsOf } from "./compare-quotes";

const read = (quotes: Parameters<typeof compareQuotes>[0], model: string | null = null) =>
  compareQuotes(quotes, model).map(({ quote, mark, more }) => [quote.id, mark, more]);

describe("compareQuotes", () => {
  it("orders by total and compares inside each model (AC-4)", () => {
    expect(read(CAMERA_QUOTES)).toEqual([
      ["cam-b", null, 0],
      ["cam-a", "lowest_of_model", 0],
      ["cam-c", null, 8000],
    ]);
    expect(modelsOf(CAMERA_QUOTES).map((model) => model.label)).toEqual(["Modelo 1", "Modelo 2"]);
  });

  it("compares only the model of the filter", () => {
    expect(read(CAMERA_QUOTES, "modelo 1")).toEqual([
      ["cam-a", "lowest", 0],
      ["cam-c", null, 8000],
    ]);
    expect(read(CAMERA_QUOTES, "modelo 2")).toEqual([["cam-b", null, 0]]);
  });

  it("marks every tie, and compares the quotes without a model among themselves", () => {
    const quotes = [
      aQuote({ id: "a", total: 100 }),
      aQuote({ id: "b", total: 100 }),
      aQuote({ id: "c", model: "X", total: 50 }),
    ];
    expect(read(quotes)).toEqual([
      ["c", null, 0],
      ["a", "lowest_of_model", 0],
      ["b", "lowest_of_model", 0],
    ]);
    expect(read(quotes.slice(0, 2))).toEqual([
      ["a", "lowest", 0],
      ["b", "lowest", 0],
    ]);
  });
});
