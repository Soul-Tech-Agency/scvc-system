"use client";

import { useId } from "react";

import { useFilterOnPaper } from "@/components/shared/filter-bar";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { CROPS, PRODUCT_CATEGORIES, productCategory } from "@/lib/product-categories";

import {
  COMPANY_STOCK_LABEL,
  NEGATIVE_BALANCE_TEXTS,
  WITHOUT_HARVEST_LABEL,
  optionCountText,
} from "../lib/labels";
import { COMPANY_OWNER, WITHOUT_HARVEST } from "../lib/stock-params";

export const CHOOSE_CATEGORY_FIRST = "Escolha uma categoria.";

type FilterProps = {
  value: string | null;
  onChange: (value: string | null) => void;
};

export function ProductFilter({ value, onChange }: FilterProps) {
  return (
    <ProductCombobox
      variant="filter"
      label="Produto"
      allOptionLabel="Todos os produtos"
      value={value}
      onChange={(next) => onChange(next)}
    />
  );
}

export function OwnerFilter({ value, onChange }: FilterProps) {
  return (
    <PartnerCombobox
      variant="filter"
      label="Dono"
      allOptionLabel="Todos os donos"
      leadingOptions={[{ value: COMPANY_OWNER, label: COMPANY_STOCK_LABEL }]}
      value={value}
      onChange={(next) => onChange(next)}
    />
  );
}

export function HarvestFilter({
  value,
  onChange,
  label = "Safra",
  withoutHarvest = true,
}: FilterProps & { label?: string; withoutHarvest?: boolean }) {
  return (
    <HarvestSelect
      variant="filter"
      label={label}
      allLabel="Todas"
      allOptionLabel="Todas as safras"
      trailingOptions={
        withoutHarvest ? [{ value: WITHOUT_HARVEST, label: WITHOUT_HARVEST_LABEL }] : []
      }
      value={value}
      onChange={(next) => onChange(next)}
    />
  );
}

const CATEGORY_OPTIONS = PRODUCT_CATEGORIES.map(({ value, label }) => ({ value, label }));

export function CategoryFilter({ value, onChange }: FilterProps) {
  return (
    <OptionCombobox
      variant="filter"
      label="Categoria"
      allLabel="Todas"
      allOptionLabel="Todas as categorias"
      placeholder="Escolha a categoria"
      searchLabel="Buscar categoria"
      emptyText="Nenhuma categoria encontrada."
      countText={optionCountText("categoria", "categorias")}
      options={CATEGORY_OPTIONS}
      value={value}
      onChange={onChange}
    />
  );
}

export function SubcategoryFilter({
  category,
  value,
  onChange,
  label = "Tipo",
}: FilterProps & { category: string | null; label?: string }) {
  const hintId = useId();
  const options = category
    ? (productCategory(category)?.subcategories ?? []).map(({ value: code, label: text }) => ({
        value: code,
        label: text,
      }))
    : [];
  const disabled = category === null || options.length === 0;
  return (
    <div className="flex flex-col gap-1 md:flex-row md:items-center md:gap-2">
      <OptionCombobox
        variant="filter"
        label={label}
        allLabel="Todos"
        allOptionLabel="Todos os tipos"
        placeholder="Escolha o tipo"
        searchLabel="Buscar tipo"
        emptyText="Nenhum tipo encontrado."
        countText={optionCountText("tipo", "tipos")}
        options={options}
        value={value}
        onChange={onChange}
        disabled={disabled}
        aria-describedby={category === null ? hintId : undefined}
      />
      {category === null ? (
        <p id={hintId} className="text-sm text-muted-foreground">
          {CHOOSE_CATEGORY_FIRST}
        </p>
      ) : null}
    </div>
  );
}

const CROP_OPTIONS = CROPS.map(({ value, label }) => ({ value, label }));

export function CropFilter({ value, onChange }: FilterProps) {
  return (
    <OptionCombobox
      variant="filter"
      label="Cultura"
      allLabel="Todas"
      allOptionLabel="Todas as culturas"
      placeholder="Escolha a cultura"
      searchLabel="Buscar cultura"
      emptyText="Nenhuma cultura encontrada."
      countText={optionCountText("cultura", "culturas")}
      options={CROP_OPTIONS}
      value={value}
      onChange={onChange}
    />
  );
}

export function ZeroBalancesSwitch({
  checked,
  onChange,
  disabledHint,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabledHint?: string;
}) {
  const id = useId();
  const hintId = useId();
  const disabled = disabledHint !== undefined;
  return (
    <div className="flex min-h-11 flex-col justify-center md:min-h-10">
      <div className="flex items-center gap-2">
        <Switch
          id={id}
          checked={checked && !disabled}
          disabled={disabled}
          aria-describedby={disabled ? hintId : undefined}
          onCheckedChange={onChange}
        />
        <Label htmlFor={id} className="font-normal">
          Mostrar saldos zerados
        </Label>
      </div>
      {disabled ? (
        <p id={hintId} className="text-sm text-muted-foreground">
          {disabledHint}
        </p>
      ) : null}
    </div>
  );
}

export function NegativeBalancesSwitch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  const id = useId();
  useFilterOnPaper(NEGATIVE_BALANCE_TEXTS.onlyNegative, checked ? "" : null);
  return (
    <div className="flex min-h-11 items-center gap-2 md:min-h-10">
      <Switch id={id} checked={checked} onCheckedChange={onChange} />
      <Label htmlFor={id} className="font-normal">
        {NEGATIVE_BALANCE_TEXTS.onlyNegative}
      </Label>
    </div>
  );
}

export function ClosedHarvestsSwitch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  const id = useId();
  useFilterOnPaper(NEGATIVE_BALANCE_TEXTS.showClosed, checked ? "" : null);
  return (
    <div className="flex min-h-11 items-center gap-2 md:min-h-10">
      <Switch id={id} checked={checked} onCheckedChange={onChange} />
      <Label htmlFor={id} className="font-normal">
        {NEGATIVE_BALANCE_TEXTS.showClosed}
      </Label>
    </div>
  );
}
