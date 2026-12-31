#!/usr/bin/env python3
"""Ensaio da publicacao 2b: r2a -> junta-52, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py e ensaio_publicacao-r1.py na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r2b.py --pasta PASTA_NOVA
Reusa o ensaio da r1 e troca so o que muda. Ver LEIA-r2b.md.
"""
import datetime as dt
import importlib.util
import json
import sys
import threading
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r1", Path(__file__).resolve().parent / "ensaio_publicacao-r1.py")
r1 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r1)
base, Parada = r1.base, r1.Parada

r1.ANTIGA = "62fd2ec02f2867a83687d418d0afffb26d223e8d"
r1.NOVA = "3fa66aa514415ecc202b1a6b15cfe83744bfcdd5"
r1.VOLTA = "c495ea7bcd5f0969773da624f5134efcffcaead3"
r1.QUANTAS = 56
r1.TOCADAS += ("finance.contracts", "finance.purchases", "finance.brokerages", "weighing.tickets",
               "weighing.ticket_stock")
r1.PADROES.update({
    ("finance.brokerages", "on_net"): False,
    ("weighing.tickets", "warns_single_discount"): False,
})
r1.ESCRITAS = {
    "antiga": r1.ESCRITAS["antiga"] + [("post", "/employees"), ("put", "/sales/{id}/allocations")],
    "nova": [("put", "/sales/{id}/allocations"), ("post", "/intercompany-settlements/both-sides"),
             ("post", "/employees/{id}/salary-launches/stop")],
}
CONTAS = ("SELECT count(*) FROM finance.titles t WHERE t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL "
          "AND ((t.origin = 'sale' AND t.origin_id = '{v}') OR (t.origin = 'sale_allocation' AND t.origin_id IN "
          "(SELECT id FROM finance.sale_allocations WHERE sale_id = '{v}')))")
ITENS = (
    "nova: baixa nos dois lados recusada",
    "volta: ticket dividido aparece e conta uma vez",
    "volta: conta estornada continua visível",
    "volta: salário parado se comporta como o documentado",
    "volta: corretagem sobre o líquido é recusada",
    "volta: cotação guardada como referência não se apaga",
    "ida de novo: ticket dividido aparece e conta uma vez",
)


(NOS_DOIS, DIVIDIDO, ESTORNADA, SALARIO, LIQUIDO, COTACAO, DIVIDIDO_DE_NOVO) = ITENS
REPETIDO = "volta: o mesmo pedido repetido não cria duas contas da venda"
RECUSA_PURA = "a antiga pura recusa o banco migrado"
# O que a nova mostra a mais que a volta, por rota e campo (LEIA-r2b.md explica cada um). Nada alem disto.
PERMISSOES_NOVAS = {"payroll_guide:manage", "price:negotiate", "stock_entry_exit:create"}
INDICADORES_NOVOS = {"finance.interest_paid", "finance.interest_received", "finance.discount_obtained",
                     "finance.discount_given"}


class Montagem(r1.Montagem):
    def monta_volta(self):
        """A volta e um commit pronto: aqui so se prova que as tres versoes combinam nas migrations."""
        def migrations(ref):
            linhas = (linha.split("\t") for linha in self.git("ls-tree", "-r", ref, "--", "backend").splitlines())
            return {caminho: meta.split()[2] for meta, caminho in linhas if "/migrations/" in caminho}

        antiga, nova, volta = (migrations(ref) for ref in (r1.ANTIGA, r1.NOVA, r1.VOLTA))
        faltam = sorted(c for c, blob in antiga.items() if nova.get(c) != blob or volta.get(c) != blob)
        if faltam:
            raise Parada(f"DEFEITO DE LANÇAMENTO: migration da antiga ausente ou mudada: {', '.join(faltam[:5])}")
        if nova != volta:
            fora = sorted(c for c in {*nova, *volta} if nova.get(c) != volta.get(c))
            raise Parada(f"DEFEITO DE LANÇAMENTO: a volta não leva as migrations da nova: {', '.join(fora[:5])}")
        return r1.VOLTA

    def confere_imagens(self):
        # O relatorio conta textos distintos: duas migrations com o mesmo texto contam uma vez.
        for arvore in self.arvores:
            textos = {}
            for chave, (blob, _) in self.migs[arvore].items():
                textos.setdefault(blob, []).append(f"{chave[0]} {chave[1]}")
            iguais = [" = ".join(chaves) for chaves in textos.values() if len(chaves) > 1]
            if iguais:
                self.nota(f"árvore {arvore[:12]}: {len(self.migs[arvore])} migrations, {len(textos)} textos distintos; "
                          f"texto idêntico em {'; '.join(iguais)}")
        super().confere_imagens()

    def escreve(self, fim=None):
        super().escreve(fim)
        if not (self.pasta and (relatorio := self.pasta / "relatorio.md").is_file()):
            return
        texto = relatorio.read_text(encoding="utf-8").replace(
            "Volta = código de 0198102c com as migrations da nova.", f"Volta = {r1.VOLTA[:9]}.")
        # Os itens do banco ficam no estado, e nao aqui: sem esta tabela o relatorio nao os mostrava.
        linhas = [f"| {nome} | {'SIM' if certo else 'NÃO'} | {detalhe.replace('|', '/').replace(chr(10), ' ')} |"
                  for estado in self.estados for nome, (certo, detalhe) in estado.itens.items()]
        if linhas:
            texto += "\n".join(["", "## Itens do banco: ida, volta e ida de novo", "",
                                "| Item | Resultado | Detalhe |", "|---|---|---|", *linhas, ""])
        relatorio.write_text(texto, encoding="utf-8")


class Estado(r1.Estado):
    def registra(self, nome, certo, detalhe):
        self.itens[nome] = (bool(certo), self.esconde(detalhe))
        self.diz(f"{'SIM' if certo else 'NÃO'}  {nome}{': ' + detalhe if detalhe else ''}")
        self.escreve()

    def anota(self, nome, certo, detalhe=""):
        """Como marca, sem parar: um NÃO aqui não esconde as outras provas, e o resultado final continua NÃO."""
        self.registra(self.item(nome), certo, detalhe)

    def marca(self, nome, certo, detalhe=""):
        # So a versao que nao sobe impede o que vem depois; o resto fica NÃO e o ensaio continua.
        if nome not in self.itens or nome.endswith(base.CONFERENCIAS[0]):
            return super().marca(nome, certo, detalhe)
        if self.itens[nome][0] is not False:  # um NÃO nunca vira SIM
            self.registra(nome, certo, detalhe)

    def trabalha(self):
        try:
            self.ciclo()
        except Exception as erro:
            self.fim = f"PAROU: {erro}" if isinstance(erro, Parada) else \
                f"PAROU por um defeito do próprio script: {type(erro).__name__}: {erro}"
            # A recusa da antiga pura so depende do banco ja migrado.
            migrado = self.itens.get(self.item(f"ida: {base.CONFERENCIAS[0]}"), (None,))[0]
            if migrado and self.itens[self.item(RECUSA_PURA)][0] is None and not str(erro).startswith(
                    ("interrompido", "passou do limite", "parado")):
                self.tenta([RECUSA_PURA], super().prova_recusa)
        self.encerra()

    def abre_tudo(self):
        self.ultimo = super().abre_tudo()
        return self.ultimo

    def sem_o_explicado(self, rota, corpo):
        """A resposta da nova sem as diferencas ja explicadas, para comparar com a da volta."""
        if not isinstance(corpo, dict) or "data" not in corpo:
            return corpo
        corpo = json.loads(json.dumps(corpo))
        data = corpo["data"]
        if rota == "/permissions":
            corpo["data"] = [p for p in data if p not in PERMISSOES_NOVAS]
        elif rota == "/dashboard/catalog":
            data["metrics"] = [m for m in data["metrics"] if m["id"] not in INDICADORES_NOVOS]
        elif rota == "/employees/{id}/salary-launches":
            for mes in data:
                if mes.get("cancel_reason") == "stopped":
                    mes["cancel_reason"] = "terminated"
        elif rota in ("/purchases", "/purchases/{id}"):
            for compra in data if isinstance(data, list) else [data]:
                if compra["id"] == getattr(self, "compra_digitada", None):
                    compra["spot_price"] = None
        return corpo

    def compara(self, nome, quem, na_nova=None, instaveis=()):
        na_nova = {chave: (codigo, self.sem_o_explicado(self.modelos.get(chave[1]), corpo))
                   for chave, (codigo, corpo) in (na_nova or {}).items()}
        super().compara(nome, quem, na_nova, instaveis)
        campos = {}
        for chave, (codigo, corpo) in self.ultimo.items():
            la_codigo, la = na_nova.get(chave, (None, None))
            if codigo == la_codigo == 200 and chave not in instaveis:
                campos.setdefault(self.modelos[chave[1]], set()).update(self.diferencas(corpo, la))
        for rota, quais in sorted(campos.items()):
            if quais:
                self.nota(f"{nome}: {rota}, campos diferentes: {'; '.join(sorted(quais)[:20])}")

    def tenta(self, nomes, passo):
        """Roda um passo que só serve a estas provas; recusado, elas saem NÃO com a resposta."""
        try:
            passo()
            return True
        except Exception as erro:
            if str(erro).startswith(("interrompido", "passou do limite", "parado")):
                raise
            for nome in nomes:
                self.anota(nome, False, f"{type(erro).__name__}: {erro}")
                self.recusadas.add(nome)
            return False

    def prepara(self):
        self.recusadas = set()
        super().prepara()
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    def foto(self):
        """Tambem as areas que o ensaio comum nao olha e que esta publicacao muda."""
        foto = super().foto()
        for tabela, in self.sql("SELECT schemaname || '.' || tablename FROM pg_tables WHERE schemaname IN "
                                "('staff', 'procurement', 'farming') AND tablename NOT IN ('_sqlx_migrations', "
                                "'inbox') ORDER BY 1"):
            chave = [c for c, in self.sql(
                "SELECT a.attname FROM pg_index i JOIN pg_attribute a ON a.attrelid = i.indrelid "
                f"AND a.attnum = ANY (i.indkey) WHERE i.indisprimary AND i.indrelid = '{tabela}'::regclass")]
            linhas = json.loads(self.sql(f"SELECT coalesce(jsonb_agg(to_jsonb(t)), '[]')::text FROM {tabela} t")[0][0])
            foto[tabela] = {json.dumps([linha[c] for c in chave] or linha, sort_keys=True): linha for linha in linhas}
        return foto

    def funcionario_com_salario(self, empresa, nome):
        parceiro = self.api("POST", "/partners", {"name": nome, "types": ["employee"], "person_kind": "individual"},
                            empresa=empresa)["id"]
        # Registrado: paga no 5o dia util (sem pay_day) e exige funcao e categoria de despesa.
        return self.api("POST", "/employees", {
            "partner_id": parceiro, "kind": "registered", "job_title": "Ajudante", "salary": 200_000,
            "salary_category_id": self.alvos[empresa]["despesa"], "admitted_on": self.hoje.isoformat()},
            empresa=empresa)["id"]

    def cria_dados(self):
        mes = super().cria_dados()

        def funcionario():
            self.parado = self.funcionario_com_salario(self.empresas[0], "Funcionário Inventado Um")

        self.tenta([SALARIO], funcionario)
        return mes

    def venda_nova(self, placa, kg):
        """Ticket de saida digitado e a venda que nasce dele."""
        e = self.empresas[0]
        a, (produto, safra) = self.alvos[e], self.produto2[e]
        ticket = self.api("POST", "/manual-tickets", {
            "direction": "outbound", "product_id": produto, "own_stock": True, "harvest_id": safra,
            "partners": {"customer": a["comprador"]}, "gross_weight_kg": 15_000 + kg, "tare_weight_kg": 15_000,
            "tractor_plate": placa, "reason": "paper_ticket",
            "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=2)).isoformat()},
            empresa=e)["id"]
        self.espera(120, "o ticket de saída no estoque", lambda: self.ticket_lancado(e, ticket))
        return self.espera(90, "a venda do ticket", lambda: self.api(
            "GET", f"/sales?ticket_id={ticket}", empresa=e))[0]["id"]

    def contrato(self, **troca):
        e = self.empresas[0]
        a = self.alvos[e]
        return self.api("POST", "/contracts", {
            **a["comum"], "kind": "sale", "partner_id": a["comprador"], "pricing": "fixed", "price_per_sack": 13_000,
            "payment_modality": "term", "payment_term_days": 30, **troca}, empresa=e)["id"]

    def grava_na_nova(self):
        """Uma linha, pela API da nova, de cada coisa que a volta precisa ler ou tem de recusar."""
        self.tenta([DIVIDIDO, ESTORNADA, DIVIDIDO_DE_NOVO], self.grava_divisao)
        self.tenta([NOS_DOIS], self.pede_nos_dois)
        if SALARIO not in self.recusadas:
            self.tenta([SALARIO], self.grava_salario)
        self.tenta([LIQUIDO], self.grava_liquido)
        self.tenta([COTACAO], self.grava_cotacao)

    def grava_divisao(self):
        """Ticket dividido em dois contratos; ligar antes ao primeiro faz a divisao estornar a conta inteira."""
        e = self.empresas[0]
        self.partes = {self.contrato(): 6_000_000, self.contrato(): 4_000_000}
        self.venda = self.venda_nova("MNO1P23", 10_000)
        self.api("PATCH", f"/sales/{self.venda}", {"contract_id": next(iter(self.partes))}, empresa=e)
        versao = self.api("GET", f"/sales/{self.venda}", empresa=e)["version"]
        self.api("PUT", f"/sales/{self.venda}/allocations", {
            "version": versao, "confirm_end_allocations": True,
            "allocations": [{"contract_id": c, "quantity": q} for c, q in self.partes.items()]}, empresa=e)
        estornadas = self.sql(
            "SELECT t.id FROM finance.titles t WHERE t.reversed_by_offset_id IS NOT NULL AND t.origin_id IN "
            f"(SELECT id FROM finance.sale_allocations WHERE sale_id = '{self.venda}' UNION SELECT '{self.venda}')")
        if not estornadas:
            raise Parada("a divisão não estornou nenhuma conta: não há o que provar sobre contas estornadas")
        self.estornada = estornadas[0][0]
        self.extras += [("/sales/{id}", f"/sales/{self.venda}"), ("/titles/{id}", f"/titles/{self.estornada}")]
        for contrato in self.partes:
            self.extras += [("/contracts/{id}", f"/contracts/{contrato}"),
                            ("/sales?contract_id=", f"/sales?contract_id={contrato}")]

    def pede_nos_dois(self):
        """Baixa nos dois lados: desligada de proposito."""
        e = self.empresas[0]
        caixa = self.api("POST", "/accounts", {"name": "Caixa 2b", "kind": "cash", "opening_balance": 1_000_000,
                                               "opening_on": self.hoje.isoformat()}, empresa=e)["id"]
        outra = self.sql(f"SELECT id FROM finance.accounts WHERE company_id = '{self.empresas[1]}' LIMIT 1")[0][0]
        baixas = "SELECT count(*) FROM finance.settlements"
        antes = self.sql(baixas)
        codigo, corpo = self.pede(e, "POST", "/intercompany-settlements/both-sides", {
            "title_id": self.deve, "version": self.api("GET", f"/titles/{self.deve}", empresa=e)["version"],
            "account_id": caixa, "other_account_id": outra, "amount": 1_000, "settled_on": self.hoje.isoformat()})
        iguais = self.sql(baixas) == antes
        self.anota(NOS_DOIS, 400 <= codigo < 500 and "both_sides_payment_off" in json.dumps(corpo) and iguais,
                   f"respondeu {codigo}: {json.dumps(corpo)[:200]}; baixas antes e depois iguais: {iguais}")

    def grava_salario(self):
        """Salario parado: o do funcionario da antiga e o de um que a volta vai apagar."""
        e = self.empresas[0]
        self.apagado = self.funcionario_com_salario(e, "Funcionário Inventado Dois")
        dois = f"('{self.parado}', '{self.apagado}')"
        contas = ("SELECT t.id FROM finance.titles t JOIN finance.employee_payments p "
                  "ON t.origin = 'employee_payment' AND t.origin_id = p.id WHERE p.employee_id IN "
                  # O financeiro guarda o parceiro do funcionario, nao o id dele no RH.
                  f"(SELECT partner_id FROM staff.employees WHERE id IN {dois})")
        apagadas = "SELECT id FROM finance.titles WHERE deleted_at IS NOT NULL"
        antes = {linha[0] for linha in self.sql(apagadas)}
        for funcionario in (self.parado, self.apagado):
            self.api("POST", f"/employees/{funcionario}/salary-launches/stop",
                     {"month": self.hoje.strftime("%Y-%m"), "reason": "Parada inventada do ensaio."}, empresa=e)
        # Parar o salario retira o mes, e o financeiro apaga a conta a pagar dele: esperar antes de abrir as rotas.
        self.espera(90, "o financeiro retirar as contas do salário parado", lambda: not self.sql(
            f"SELECT 1 FROM staff.salary_launches WHERE employee_id IN {dois} AND status IN ('requested', 'withdrawing')")
            and not self.sql(contas + " AND t.deleted_at IS NULL"))
        sumiram = {linha[0] for linha in self.sql(apagadas)} - antes
        deles = {linha[0] for linha in self.sql(contas)}
        if sumiram - deles:
            raise Parada(f"a parada apagou contas que não são do salário parado: {sorted(sumiram - deles)}")
        # O endereco de uma conta que o proprio ensaio retirou sai da lista a abrir; a rota continua cobrada.
        for chave, ids in self.ids.items():
            if chave[1] == "/titles":
                ids[:] = [i for i in ids if i not in sumiram]
        self.nota(f"parada de salário: o financeiro apagou {len(sumiram)} conta(s) a pagar dos dois: {sorted(sumiram)}")
        self.lancamentos = self.salarios()
        self.extras.append(("/employees/{id}/salary-launches", f"/employees/{self.parado}/salary-launches"))

    def pessoa_de_fora(self, nome, tipo):
        return self.api("POST", "/partners", {"name": nome, "types": [tipo], "person_kind": "individual"},
                        empresa=self.empresas[0])["id"]

    def compra_solta(self, produtor):
        produto, safra = self.produto2[self.empresas[0]]
        return {"producer_id": produtor, "product_id": produto, "harvest_id": safra, "quantity": 600_000,
                "purchased_on": self.hoje.isoformat(), "confirm_negative_balance": True}

    def grava_liquido(self):
        """Corretagem sobre o liquido, que a volta nao calcula."""
        corretor = self.pessoa_de_fora("Corretor Inventado", "broker")
        produtor = self.pessoa_de_fora("Produtor Inventado", "producer")
        self.liquido = self.contrato(kind="purchase", partner_id=produtor, brokerage={
            "broker_id": corretor, "rate": {"kind": "percentage", "value": "0.50"}, "on_net": True,
            "due_on": (self.hoje + dt.timedelta(days=60)).isoformat()})
        self.compra = self.compra_solta(produtor)
        self.extras.append(("/contracts/{id}", f"/contracts/{self.liquido}"))

    def grava_cotacao(self):
        """Cotacao guardada como referencia de uma compra com preco digitado (que vai junto de spot_price)."""
        e = self.empresas[0]
        produtor = self.pessoa_de_fora("Produtor Inventado Dois", "producer")
        self.cotacao = self.api("POST", "/board-prices", {"product_id": self.produto2[e][0],
                                                          "price_per_sack": 12_700}, empresa=e)["id"]
        self.compra_digitada = self.api("POST", "/purchases", {
            **self.compra_solta(produtor), "price_per_sack": 12_000, "spot_price": {}}, empresa=e)["id"]
        referencias = self.sql("SELECT count(*) FROM finance.purchase_lousa_references "
                               f"WHERE board_price_id = '{self.cotacao}'")[0][0]
        if referencias != "1":
            raise Parada(f"a cotação ficou com {referencias} referência(s) de compra, e não 1")
        self.extras.append(("/board-prices/{id}", f"/board-prices/{self.cotacao}"))

    def salarios(self):
        return self.sql("SELECT count(*), count(*) FILTER (WHERE stopped) FROM staff.salary_launches "
                        f"WHERE employee_id = '{self.parado}'")

    def divisao(self, quando):
        e = self.empresas[0]
        erros = []
        venda = self.api("GET", f"/sales/{self.venda}", empresa=e)
        vieram = {p["contract_id"]: p["quantity"] for p in venda["allocations"]}
        if vieram != self.partes:
            erros.append(f"a venda mostra {sorted(vieram.values())}")
        for contrato, quantidade in self.partes.items():
            entregue = self.api("GET", f"/contracts/{contrato}", empresa=e)["delivered"]
            lista = [v["id"] for v in self.api("GET", f"/sales?contract_id={contrato}", empresa=e)]
            if entregue != quantidade or lista != [self.venda]:
                erros.append(f"contrato de {quantidade}: entregue {entregue}, {len(lista)} venda(s) na lista")
        contas = self.sql(CONTAS.format(v=self.venda))[0][0]
        repetidas = self.sql(
            "SELECT origin_id FROM finance.titles WHERE deleted_at IS NULL AND reversed_by_offset_id IS NULL "
            "AND origin IN ('sale', 'sale_allocation') GROUP BY origin, origin_id HAVING count(*) > 1")
        if contas != str(len(self.partes)) or repetidas:
            erros.append(f"{contas} contas vivas para {len(self.partes)} partes; origens repetidas: {len(repetidas)}")
        self.anota(f"{quando}: ticket dividido aparece e conta uma vez", not erros,
                   "; ".join(erros) or f"{len(self.partes)} partes, {contas} contas vivas")

    def confere_volta(self):
        for nome, prova in ((DIVIDIDO, lambda: self.divisao("volta")), (ESTORNADA, self.prova_estornada),
                            (SALARIO, self.prova_salario), (LIQUIDO, self.prova_liquido),
                            (COTACAO, self.prova_cotacao)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def prova_estornada(self):
        conta = self.api("GET", f"/titles/{self.estornada}", empresa=self.empresas[0])
        self.anota(ESTORNADA, conta["status"] == "reversed" and conta["reversed_amount"] > 0,
                   f"situação {conta['status']}, estornado {conta['reversed_amount']}")

    def prova_salario(self):
        e, erros = self.empresas[0], []
        if self.salarios() != self.lancamentos:
            erros.append(f"lançamentos do salário parado: {self.lancamentos} -> {self.salarios()}")
        paradas = f"SELECT count(*) FROM staff.salary_stops WHERE employee_id = '{self.apagado}'"
        # Remover so esconde (na 2b tambem): a parada fica. Quem apaga a linha e o expurgo.
        for nome, fica, pedido in (
                ("remover", "1", lambda: self.pede(e, "DELETE", f"/employees/{self.apagado}")),
                ("expurgar", "0", lambda: self.pede(e, "POST", f"/employees/{self.apagado}/purge"))):
            codigo, corpo = pedido()
            sobram = self.sql(paradas)[0][0]
            if not 200 <= codigo < 300 or sobram != fica:
                erros.append(f"{nome} respondeu {codigo} {json.dumps(corpo)[:200]}; paradas {sobram}, e não {fica}")
                break
        self.anota(SALARIO, not erros, "; ".join(erros) or
                   f"lançamentos {self.lancamentos}; a parada fica ao remover e sai no expurgo")

    def prova_liquido(self):
        compras = "SELECT count(*) FROM finance.purchases"
        antes = self.sql(compras)
        codigo, corpo = self.pede(self.empresas[0], "POST", "/purchases",
                                  {**self.compra, "contract": {"contract_id": self.liquido}})
        iguais = self.sql(compras) == antes
        self.anota(LIQUIDO, 400 <= codigo < 500 and "brokerage_on_net_unavailable" in json.dumps(corpo) and iguais,
                   f"respondeu {codigo}: {json.dumps(corpo)[:200]}; nada gravado: {iguais}")

    def prova_cotacao(self):
        e = self.empresas[0]
        codigo, corpo = self.pede(e, "DELETE", f"/board-prices/{self.cotacao}")
        ficou = self.pede(e, "GET", f"/board-prices/{self.cotacao}")[0]
        self.anota(COTACAO, 400 <= codigo < 500 and ficou == 200,
                   f"apagar respondeu {codigo}: {json.dumps(corpo)[:200]}; depois a leitura deu {ficou}")

    def duas_vezes(self):
        """Antes, o que a volta le; depois, o mesmo PATCH oito vezes juntas e mais uma."""
        self.confere_volta()
        self.tenta([REPETIDO], self.repete)

    def repete(self):
        e = self.empresas[0]
        casos = {"preço digitado": {"price_per_sack": 13_000},
                 "ligada a contrato de preço fixo": {"contract_id": self.contrato()}}
        erros, vieram = [], []
        for k, (nome, corpo) in enumerate(casos.items()):
            venda = self.venda_nova(f"KLM{k}N12", 10_000 + 100 * k)
            largada, codigos = threading.Barrier(8), []

            def pede():
                largada.wait(timeout=30)
                codigos.append(self.pede(e, "PATCH", f"/sales/{venda}", corpo)[0])

            preso = threading.Thread(target=self.sql, args=(
                f"BEGIN; SELECT 1 FROM finance.sales WHERE id = '{venda}' FOR UPDATE; SELECT pg_sleep(5); COMMIT;",))
            preso.start()
            self.espera(30, "a venda presa no banco", lambda: self.sql(
                "SELECT 1 FROM pg_stat_activity WHERE wait_event = 'PgSleep'"), passo=0.2)
            pedidos = [threading.Thread(target=pede) for _ in range(8)]
            for pedido in pedidos:
                pedido.start()
            for pedido in pedidos:
                pedido.join()
            preso.join()
            juntos = sorted(codigos)
            codigos.append(self.pede(e, "PATCH", f"/sales/{venda}", corpo)[0])
            contas = self.sql(CONTAS.format(v=venda))[0][0]
            vieram.append(f"{nome}: respostas {sorted(codigos)}, contas da venda {contas}")
            if contas != "1":
                erros.append(f"{nome}: {contas} contas")
            if len(codigos) != 9 or juntos != [200] + [409] * 7 or not 400 <= codigos[-1] < 500 or codigos[-1] == 429:
                erros.append(f"{nome}: resposta fora do esperado")
        self.anota(REPETIDO, not erros,
                   "; ".join(erros + vieram))

    def prova_recusa(self):
        # O ciclo chama isto com a nova no ar outra vez: e a hora de olhar a divisao de novo.
        if DIVIDIDO_DE_NOVO not in self.recusadas:
            self.tenta([DIVIDIDO_DE_NOVO], lambda: self.divisao("ida de novo"))
        super().prova_recusa()


r1.Montagem, r1.Estado = Montagem, Estado

if __name__ == "__main__":
    sys.exit(r1.principal())
