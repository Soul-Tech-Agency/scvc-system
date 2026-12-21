"use client";

import {
  PICKER_PAGE_SIZE,
  RecordCombobox,
  type RecordPickerProps,
  type RecordSource,
} from "@/components/shared/record-combobox";
import { formatCount } from "@/lib/formatters";
import { productCategoryText } from "@/lib/product-categories";
import {
  fetchProduct,
  fetchProducts,
  productKeys,
  type Product,
} from "@/lib/records/products";
import { productUnitSymbol } from "@/lib/units";

export const PRODUCT_PLACEHOLDER = "Escolha o produto";
export const PRODUCT_SEARCH_LABEL = "Buscar produto";
export const PRODUCT_EMPTY_TEXT = "Nenhum produto encontrado.";
export const PRODUCT_CREATE_LABEL = "Cadastrar produto";
export const PRODUCT_CREATE_HREF = "/estoque/produtos/novo";
export const PRODUCTS_NO_PERMISSION = "Você não tem permissão para ver os produtos.";

export type ProductOptionState = {
  disabled?: boolean;
  note?: string;
};

export const EXCLUDING_PAGE_SIZE = 100;

export type ProductComboboxProps = RecordPickerProps<Product> & {
  category?: string;
  only?: string;
  excludeCategories?: readonly string[];
  subcategory?: string;
  unit?: string;
  optionState?: (product: Product) => ProductOptionState | undefined;
};

export function productCountText(count: number): string {
  return count === 1 ? "1 produto" : `${formatCount(count)} produtos`;
}

export function productSummary(product: Pick<Product, "category" | "subcategory" | "unit">): string {
  return [productCategoryText(product.category, product.subcategory), productUnitSymbol(product.unit)]
    .filter(Boolean)
    .join(" · ");
}

export function ProductCombobox({
  category: categoryProp,
  only,
  excludeCategories,
  subcategory,
  unit,
  optionState,
  companyId,
  ...props
}: ProductComboboxProps) {
  const scope = { companyId };
  const category = categoryProp ?? only;
  const excluding = (excludeCategories?.length ?? 0) > 0;
  const filtering = excluding || Boolean(unit);
  const params = (search: string) => ({
    per_page: filtering ? EXCLUDING_PAGE_SIZE : PICKER_PAGE_SIZE,
    ...(search ? { search } : {}),
    ...(category ? { category } : {}),
    ...(subcategory ? { subcategory } : {}),
  });
  const source: RecordSource<Product> = {
    readPermission: "product:read",
    createPermission: "product:create",
    createHref: PRODUCT_CREATE_HREF,
    createLabel: PRODUCT_CREATE_LABEL,
    noPermissionText: PRODUCTS_NO_PERMISSION,
    emptyText: PRODUCT_EMPTY_TEXT,
    searchLabel: PRODUCT_SEARCH_LABEL,
    placeholder: PRODUCT_PLACEHOLDER,
    countText: productCountText,
    listKey: (search) => productKeys.list(params(search), scope),
    fetchList: (search, signal) => fetchProducts(params(search), { ...scope, signal }),
    detailKey: (id) => productKeys.detail(id, scope),
    fetchDetail: (id, signal) => fetchProduct(id, { ...scope, signal }),
    include:
      filtering
        ? (product) =>
            (!unit || product.unit === unit) &&
            !(excludeCategories ?? []).includes(product.category)
        : undefined,
    maxOptions: filtering ? PICKER_PAGE_SIZE : undefined,
    recordId: (product) => product.id,
    toOption: (product) => {
      const state = optionState?.(product);
      const summary = productSummary(product);
      return {
        value: product.id,
        label: product.name,
        disabled: state?.disabled,
        description: state?.note ? (
          <>
            <span className="block">{summary}</span>
            <span className="block">{state.note}</span>
          </>
        ) : (
          summary
        ),
      };
    },
  };
  return <RecordCombobox source={source} companyId={companyId} {...props} />;
}
