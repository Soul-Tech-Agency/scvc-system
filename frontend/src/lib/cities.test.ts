import { describe, expect, it } from "vitest";

import { findCities } from "./cities";
import cities from "./ibge-cities.json";
import { BRAZILIAN_STATES } from "./states";

const all = Object.values(cities).flat();
const names = (entries: readonly string[], search: string) => findCities(entries, search).map((city) => city.name);

describe("the IBGE list", () => {
  it("has the 27 states and every city once, with a code of 7 numbers", () => {
    expect(Object.keys(cities).sort()).toEqual(BRAZILIAN_STATES.map((state) => state.code).sort());
    expect(all.filter((entry) => !/^\d{7} \S/.test(entry))).toEqual([]);
    expect(new Set(all.map((entry) => entry.slice(0, 7))).size).toBe(5571);
    expect(all).toHaveLength(5571);
  });
});

describe("findCities", () => {
  it("finds without accents, capitals, spaces, hyphens or apostrophes", () => {
    expect(findCities(cities.SP, "MARILIA")).toEqual([{ code: "3529005", name: "Marília" }]);
    expect(names(cities.RO, "ji parana")).toEqual(["Ji-Paraná"]);
    expect(names(cities.SP, "santa barbara d oeste")).toEqual(["Santa Bárbara d'Oeste"]);
  });

  it("shows first the ones that start with what was typed", () => {
    const entries = ["1000001 Nova Bela", "1000002 Bela Vista", "1000003 Campo Alto"];

    expect(names(entries, "bela")).toEqual(["Bela Vista", "Nova Bela"]);
    expect(names(entries, "")).toEqual(["Nova Bela", "Bela Vista", "Campo Alto"]);
    expect(names(entries, "xyz")).toEqual([]);
  });
});
