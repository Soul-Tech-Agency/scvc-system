import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";

import { AsyncCombobox } from "@/components/shared/async-combobox";
import { NameInput } from "@/components/shared/name-input";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { Button } from "@/components/ui/button";
import { Command, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

import { mount } from "./mount";

const OPTIONS = Array.from({ length: 60 }, (_, index) => ({ value: `u${index + 1}`, label: `Unidade ${index + 1}` }));

const NAMES = OPTIONS.slice(0, 20).map((each) => each.label);

const countText = (count: number) => `${count} unidades`;

function Lists() {
  const [selected, setSelected] = useState("");
  const [popper, setPopper] = useState("");
  const [searched, setSearched] = useState<string | null>(null);
  const [option, setOption] = useState<string | null>(null);
  const [command, setCommand] = useState("");
  const [menu, setMenu] = useState("");
  const [name, setName] = useState("");
  const labelOf = (value: string | null) => OPTIONS.find((each) => each.value === value)?.label ?? null;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <NameInput
        aria-label="Nome"
        value={name}
        onChange={setName}
        suggest={() => Promise.resolve(NAMES)}
        suggestKey={(term) => ["names", term]}
      />
      <Select value={selected} onValueChange={setSelected}>
        <SelectTrigger aria-label="Seleção">
          <SelectValue placeholder="Escolha" />
        </SelectTrigger>
        <SelectContent>
          {OPTIONS.map((each) => (
            <SelectItem key={each.value} value={each.value}>
              {each.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Select value={popper} onValueChange={setPopper}>
        <SelectTrigger aria-label="Seleção abaixo">
          <SelectValue placeholder="Escolha" />
        </SelectTrigger>
        <SelectContent position="popper">
          {OPTIONS.map((each) => (
            <SelectItem key={each.value} value={each.value}>
              {each.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <AsyncCombobox
        aria-label="Busca"
        value={searched}
        selectedLabel={labelOf(searched)}
        onChange={(next) => setSearched(next?.value ?? null)}
        options={OPTIONS}
        onSearchChange={() => undefined}
        placeholder="Escolha"
        searchLabel="Buscar unidade"
        emptyText="Nenhuma unidade."
        countText={countText}
      />
      <label htmlFor="opcoes">Opções</label>
      <OptionCombobox
        id="opcoes"
        value={option}
        onChange={setOption}
        options={OPTIONS}
        placeholder="Escolha"
        searchLabel="Buscar unidade"
        emptyText="Nenhuma unidade."
        countText={countText}
      />
      <Popover>
        <PopoverTrigger asChild>
          <Button variant="outline" aria-label="Painel">
            {command || "Escolha"}
          </Button>
        </PopoverTrigger>
        <PopoverContent align="start" className="p-0">
          <Command label="Unidades">
            <CommandInput />
            <CommandList>
              <CommandGroup>
                {OPTIONS.map((each) => (
                  <CommandItem key={each.value} value={each.label} onSelect={() => setCommand(each.label)}>
                    {each.label}
                  </CommandItem>
                ))}
              </CommandGroup>
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="outline" aria-label="Menu">
            {menu || "Escolha"}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent>
          {OPTIONS.map((each) => (
            <DropdownMenuItem key={each.value} onSelect={() => setMenu(each.label)}>
              {each.label}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

function Fixture() {
  if (new URLSearchParams(window.location.search).get("cenario") !== "dialogo") return <Lists />;
  return (
    <Dialog>
      <DialogTrigger asChild>
        <Button>Abrir</Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Unidades</DialogTitle>
          <DialogDescription>Escolha em cada lista.</DialogDescription>
        </DialogHeader>
        <Lists />
      </DialogContent>
    </Dialog>
  );
}

mount(
  <QueryClientProvider client={new QueryClient()}>
    <Fixture />
  </QueryClientProvider>,
);
