#!/usr/bin/env python3
"""Ensaio 11: a linha da compra aberta pela nota, ida, volta e ida de novo. SO NA NUVEM.

  python3 ensaio_publicacao-r11.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r11.py --autoteste

Faz tudo o que o ensaio 10 faz e, a mais, o que a nota abre. Ver LEIA-r11.md.
"""
import datetime as dt
import importlib.util
import sys
import time
from decimal import Decimal
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r10", Path(__file__).resolve().parent / "ensaio_publicacao-r10.py")
r10 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r10)
r9, r7, r1 = r10.r9, r10.r7, r10.r1
Parada, T, MOTIVO = r10.Parada, r10.T, r10.MOTIVO

r7.NOVA = "e8f9e6c54aac010912dc233b58a5936e93d092b5"
r7.VOLTA = "799fed04dbc78ef9ccd7eb67f6a2d55a7d232716"

TABELA, LIGACAO = "finance.input_purchase_fiscal_notes", "InputPurchaseOpenedFromNote"
COPIA = "finance.fiscal_notes"
TEM_COMPRA, TEM_TICKET, TICKET_PRESO = "invoice_has_purchase", "invoice_has_ticket", "ticket_note_has_purchase"
REPETIDA, VENDA_COMPRADA = "possible_duplicate_title", "invoice_sale_has_purchase"
ITENS = (
    "nova: a nota abre a compra de insumos, fica ligada a ela e não abre outra",
    "nova: nota de ticket que está no estoque não abre compra de insumos nem é ligada a uma",
    "nova: ticket fora do estoque, com a nota numa compra de insumos, não volta ao estoque",
    "nova: com a entrega já comprada, a nota da venda pergunta; confirmada, registra; outra entrega é recusada",
    "nova: contrato de compra com os dados da nota da venda",
    "nova: compra aberta pela nota com o aviso da ligação preso na fila",
    "volta: notas, compras e contrato são lidos iguais, e a nota ligada não abre compra de grão",
    "volta: o aviso da ligação espera na fila, sem tentativa nem falha",
    "volta: limites conhecidos: o ticket preso relançado entra no estoque, e a ligação da nota pode ser tirada",
    "ida de novo: o aviso que esperava liga a nota",
    "ida de novo: as compras seguram as notas, até a que foi desligada na volta, e a nota do ticket é recusada",
    "ida de novo: outra nota de venda, com a entrega comprada antes da volta, ainda pergunta e registra confirmada",
)
(N_NOTA, N_TICKET, N_PRESO, N_VIAGEM, N_CONTRATO, N_AVISO, V_NOTAS, V_AVISO, V_LIMITES, I_AVISO, I_NOTAS,
 I_VIAGEM) = ITENS
PASSOS = {
    "nova": ((N_NOTA, "nova_nota"), (N_TICKET, "nova_ticket"), (N_PRESO, "nova_preso"), (N_VIAGEM, "nova_viagem"),
             (N_CONTRATO, "nova_contrato"), (N_AVISO, "nova_aviso")),
    "volta": ((V_NOTAS, "volta_notas"), (V_AVISO, "volta_aviso"), (V_LIMITES, "volta_limites")),
    "ida": ((I_AVISO, "ida_aviso"), (I_NOTAS, "ida_notas"), (I_VIAGEM, "ida_viagem")),
}
ITENS_DO_10 = len(r10.ITENS)
r10.ITENS = (*r10.ITENS, *ITENS)
r10.PASSOS = {fase: (*passos, *PASSOS[fase]) for fase, passos in r10.PASSOS.items()}
DO_CONTRATO = ("kind", "status", "partner_id", "product_id", "quantity", "price_per_sack")


def item_da_nota(cfop, quilos, preco):
    return (f'<det nItem="1"><prod><cProd>1</cProd><xProd>PRODUTO INVENTADO</xProd><NCM>31052000</NCM>'
            f"<CFOP>{cfop}</CFOP><uCom>KG</uCom><qCom>{quilos}.0000</qCom><vUnCom>{preco}</vUnCom>"
            f"<uTrib>KG</uTrib><qTrib>{quilos}.0000</qTrib></prod></det>")


def xml_da_nota(dia, numero, total, item, cita=None):
    """Uma NF-e inventada, para a primeira companhia; `cita` e o numero da nota da venda que ela entrega."""
    venda = f"<NFref><refNFe>{r9.chave_da_nota(dia, cita)}</refNFe></NFref>" if cita else ""
    return ('<?xml version="1.0" encoding="UTF-8"?><NFe xmlns="http://www.portalfiscal.inf.br/nfe"><infNFe '
            f'versao="4.00" Id="NFe{r9.chave_da_nota(dia, numero)}"><ide><cUF>41</cUF><mod>55</mod><serie>1</serie>'
            f"<nNF>{numero}</nNF><dhEmi>{dia}T00:00:01-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb>"
            f"<finNFe>1</finNFe>{venda}</ide>"
            f"<emit><CNPJ>{r9.EMITENTE}</CNPJ><xNome>Fornecedor Inventado</xNome></emit>"
            "<dest><CNPJ>11222333000181</CNPJ><xNome>Cerealista Ensaio Um</xNome></dest>"
            f"{item}<total><ICMSTot><vNF>{total // 100}.{total % 100:02d}</vNF></ICMSTot></total>"
            "</infNFe></NFe>").encode()


class Estado(r10.Estado):
    # ---------- na antiga ----------

    def cria_dados(self):
        mes = super().cria_dados()
        self.emitente = self.api("POST", "/partners", {
            "name": "Fornecedor Inventado", "types": ["supplier", "producer"], "document": "45.723.174/0001-10"},
            empresa=self.f)["id"]
        self.no_estoque, self.preso = (self.entrada_digitada(n) for n in (1, 2))
        self.nfes, self.compras_de_nfe, self.contratos_da_nota = {}, {}, []
        return mes

    def entrada_digitada(self, n):
        produto, safra = self.produto2[self.f]
        quando = dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=29 + 7 * n)
        ticket = self.api("POST", "/manual-tickets", {
            "direction": "inbound", "product_id": produto, "own_stock": True, "harvest_id": safra,
            "gross_weight_kg": 30_000 + 2_300 * n, "tare_weight_kg": 15_000, "second_weighing_at": quando.isoformat(),
            "tractor_plate": f"KLM{n}N2{n}", "reason": "paper_ticket"}, empresa=self.f)["id"]
        self.espera(120, "o ticket no estoque", lambda: self.ticket_lancado(self.f, ticket))
        return ticket

    # ---------- o que o proprio ensaio muda entre uma leitura e a outra ----------

    def perdas(self, antes, depois):
        """A nota 504 e a unica que pode mudar: de sem ligacao para a compra dela, quando o aviso preso chega."""
        linhas = dict(antes.get(COPIA, {}))
        for chave, linha in linhas.items():
            agora = depois.get(COPIA, {}).get(chave, {})
            if (linha["invoice_id"] == self.nfes.get(504) and linha["operation"] is linha["operation_id"] is None
                    and (agora.get("operation"), agora.get("operation_id")) == (
                        "input_purchase", self.compras_de_nfe.get(504))):
                linhas[chave] = {**linha, "operation": agora["operation"], "operation_id": agora["operation_id"]}
        return super().perdas({**antes, COPIA: linhas} if linhas else antes, depois)

    def abre_tudo(self):
        return self.sem_o_que_muda(super().abre_tudo())

    def sem_o_que_muda(self, vieram):
        """O saldo do ticket preso sem as contagens de `grava_mais`, e, com o aviso da nota 504 ainda na fila, a
        sugestao de ligar a nota a propria compra, que a volta da e a nova nao. O resto e comparado como veio."""
        contado = sum(int(quantos) for e, _, _, quantos in self.gravados if e == self.f) // 1_000
        for (n, endereco), (codigo, corpo) in vieram.items():
            caminho = endereco.split("?")[0]
            if n or codigo != 200:
                continue
            if caminho == "/tickets/refused":
                for linha in corpo["data"]:
                    if linha["ticket"]["id"] == self.preso and linha["balance_kg"] is not None:
                        linha.update({campo: str(Decimal(linha[campo]) - contado)
                                      for campo in ("balance_kg", "balance_after_kg")})
            elif 504 in self.nfes and caminho == f"/invoices/{self.nfes[504]}" and self.sugere_a_propria(corpo["data"]):
                corpo["data"]["link_suggestion"] = None
        return vieram

    def sugere_a_propria(self, nota):
        sugestao = nota["link_suggestion"] or {}
        return (nota["operation"], sugestao.get("kind"), sugestao.get("id")) == (
            None, "input_purchase", self.compras_de_nfe.get(504))

    # ---------- a nota e a compra dela ----------

    def nota_recebida(self, numero, total, cfop="5102", cita=None, quilos=1_000, preco="1.05"):
        codigo, veio = self.manda_arquivo(self.f, "/invoices", "xml", "application/xml", xml_da_nota(
            self.hoje, numero, total, item_da_nota(cfop, quilos, preco), cita))
        if codigo != 201:
            raise Parada(f"receber a nota {numero} respondeu {codigo}: {str(veio)[:300]}")
        self.nfes[numero] = veio["data"]["id"]
        return veio["data"]["id"]

    def da_nota(self, nota, valor, **mais):
        hoje = self.hoje.isoformat()
        return {"supplier_id": self.emitente, "category_id": self.despesa, "purchased_on": hoje,
                "items": [{"product_id": self.insumo, "quantity": T, "cost": valor}],
                "installments": [{"due_on": hoje, "amount": valor}], "fiscal_invoice_id": nota, **mais}

    def abre_da_nota(self, numero, valor, liga=True, **mais):
        nota = self.nfes[numero]
        compra = self.api("POST", "/input-purchases", self.da_nota(nota, valor, **mais), empresa=self.f)
        self.compras_de_nfe[numero] = compra["id"]
        if compra["fiscal_note"] != {"invoice_id": nota, "number": str(numero)}:
            raise Parada(f"a compra da nota {numero} diz a nota {compra['fiscal_note']}")
        if liga:
            self.espera_ligar(numero)
        return compra["id"]

    def espera_ligar(self, numero):
        self.espera(120, f"a nota {numero} ligada à compra",
                    lambda: self.ligada_a(self.nfes[numero]) == ("input_purchase", self.compras_de_nfe[numero]))

    def rascunho_de(self, nota):
        return self.pede(self.f, "GET", f"/invoices/{nota}/input-purchase-draft")

    def liga(self, nota, compra):
        return self.pede(self.f, "PATCH", f"/invoices/{nota}", {
            "operation": compra and "input_purchase", "operation_id": compra})

    def amarra(self, nota, ticket):
        return self.pede(self.f, "PUT", f"/invoices/{nota}/ticket", {"ticket_id": ticket})

    def relanca_preso(self):
        return self.pede(self.f, "POST", f"/tickets/{self.preso}/repost", {})

    def compra_de(self, corpo):
        return self.pede(self.f, "POST", "/input-purchases", corpo)

    def recusa(self, nome, codigo, pedido, **campos):
        """`recusado`, e o erro diz tambem estes campos."""
        veio = []

        def pede():
            veio.append(pedido())
            return veio[0]

        erros = self.recusado(nome, f'"code": "{codigo}"', pede)
        erro = (veio[0][1] or {}).get("error", {})
        return erros or [f"{nome}: {c} veio {erro.get(c)}, e não {v}" for c, v in campos.items() if erro.get(c) != v]

    def segura_nota(self, numero):
        """A compra segura a nota: nem rascunho, nem outra compra, nem ticket, nem desligar."""
        nota, compra = self.nfes[numero], {"input_purchase_id": self.compras_de_nfe[numero]}
        return [erro for nome, pedido in (
            ("rascunho", lambda: self.rascunho_de(nota)),
            ("segunda compra", lambda: self.compra_de(self.da_nota(nota, 123_400))),
            ("ticket no estoque", lambda: self.amarra(nota, self.no_estoque)),
            ("desligar", lambda: self.liga(nota, None)),
        ) for erro in self.recusa(f"{nome} da nota {numero}", TEM_COMPRA, pedido, **compra)]

    def recusa_do_ticket(self):
        nota = self.nfes[502]
        return [erro for nome, pedido in (
            ("rascunho", lambda: self.rascunho_de(nota)),
            ("compra", lambda: self.compra_de(self.da_nota(nota, 1_220_000))),
            ("ligar à compra", lambda: self.liga(nota, self.digitada)),
        ) for erro in self.recusa(f"{nome} da nota do ticket", TEM_TICKET, pedido, ticket_id=self.no_estoque)]

    def pergunta_da_venda(self, venda, viagem, valor, valor_da_viagem):
        """A da venda pergunta por causa da entrega, e confirmada registra."""
        nota, hoje = self.nfes[venda], self.hoje.isoformat()
        codigo, veio = self.rascunho_de(nota)
        vistas = codigo == 200 and (veio["data"]["future_delivery"], veio["data"]["trips_in_purchases"])
        certas = "invoice", [{"note_number": str(viagem), "purchase_kind": "input_purchase",
                              "purchase_id": self.compras_de_nfe[viagem], "purchased_on": hoje}]
        erros = [] if vistas == certas else [f"o rascunho da venda respondeu {codigo} {vistas}"]
        erros += self.recusa("venda sem confirmar", REPETIDA, lambda: self.compra_de(self.da_nota(nota, valor)),
                             registered=[{
                                 "kind": "input_purchase", "id": self.compras_de_nfe[viagem],
                                 "label": f"Compra de insumos de {self.hoje:%d/%m/%Y}", "date": hoje,
                                 "amount": valor_da_viagem, "reason": "sale_trip"}])
        self.abre_da_nota(venda, valor, confirm_duplicate=True)
        return erros

    def retrato(self):
        veio = super().retrato()
        veio["notas"] = {n: self.ligada_a(nota) for n, nota in self.nfes.items() if n != 504}
        veio["insumos das notas"] = {n: self.situacao("input_purchases", c) for n, c in self.compras_de_nfe.items()}
        veio["contratos da nota"] = [self.termos(contrato) for contrato in self.contratos_da_nota]
        return veio

    def termos(self, contrato):
        veio = self.api("GET", f"/contracts/{contrato}", empresa=self.f)
        return [veio[campo] for campo in DO_CONTRATO]

    # ---------- na nova ----------

    def nova_nota(self):
        nota = self.nota_recebida(501, 1_110_000)
        codigo, veio = self.rascunho_de(nota)
        lido = codigo == 200 and [(veio["data"]["supplier"] or {}).get("id"), veio["data"]["items_state"],
                                  len(veio["data"]["items"]), veio["data"]["future_delivery"]]
        erros = [] if lido == [self.emitente, "read", 1, None] else [f"o rascunho respondeu {codigo} {lido}"]
        compra = self.abre_da_nota(501, 1_110_000)
        pagina = self.api("GET", f"/invoices/{nota}", empresa=self.f)["input_purchase"]
        if pagina != {"id": compra, "purchased_on": self.hoje.isoformat(), "status": "registered",
                      "opened_from_note": True}:
            erros.append(f"a página da nota diz {pagina}")
        if (linhas := self.conta_linhas(f"{TABELA} WHERE invoice_id = '{nota}' AND released_at IS NULL")) != 1:
            erros.append(f"linhas da nota: {linhas}")
        self.confere(N_NOTA, erros + self.segura_nota(501), "ligada; quatro recusas 422 com o id da compra")

    def nova_ticket(self):
        self.digitada = self.compra_insumo(self.f, self.insumo, self.despesa)[0]
        codigo, veio = self.amarra(self.nota_recebida(502, 1_220_000), self.no_estoque)
        erros = [] if codigo == 200 else [f"ligar a nota ao ticket respondeu {codigo} {str(veio)[:200]}"]
        self.confere(N_TICKET, erros + self.recusa_do_ticket(), "três recusas 422 com o id do ticket")

    def nova_preso(self):
        """A marca de recusado entra por SQL: quem a grava e a fila, e uma pessoa e recusada antes."""
        self.pede_desfazer(self.preso, "desfeito")
        nota = self.nota_recebida(503, 1_440_000)
        codigos = self.amarra(nota, self.preso)[0], self.liga(nota, self.digitada)[0]
        erros = [] if codigos == (200, 200) else [f"(ticket, compra) responderam {codigos}"]
        erros += self.recusa("relançar", TICKET_PRESO, self.relanca_preso)
        self.sql(f"UPDATE weighing.ticket_stock SET stock_status = 'rejected', stock_rejection = '{TICKET_PRESO}' "
                 f"WHERE ticket_id = '{self.preso}' AND stock_status = 'reverted'")
        self.confere(N_PRESO, erros + self.parado_no(TICKET_PRESO), "422 ao relançar; fora do estoque")

    def parado_no(self, motivo):
        t = self.ticket(self.preso)
        veio = t["stock_status"], t["stock_rejection"]
        return [] if veio == ("rejected", motivo) else [f"o ticket está {veio}"]

    def nova_viagem(self):
        self.nota_recebida(601, 3_000_000, "5922")
        self.nota_recebida(602, 500_000, "5117", cita=601)
        self.abre_da_nota(602, 500_000)
        erros = self.pergunta_da_venda(601, 602, 3_000_000, 500_000)
        outra = self.nota_recebida(603, 600_000, "5117", cita=601)
        erros += self.recusa("rascunho de outra entrega", VENDA_COMPRADA, lambda: self.rascunho_de(outra))
        erros += self.recusa("compra de outra entrega", VENDA_COMPRADA,
                             lambda: self.compra_de(self.da_nota(outra, 600_000)))
        self.nota_recebida(611, 4_000_000, "5922")
        self.nota_recebida(612, 700_000, "5117", cita=611)
        self.abre_da_nota(612, 700_000)
        self.confere(N_VIAGEM, erros, "409 com a compra da entrega, nada gravado; 201 confirmada; outra entrega, 422")

    def nova_contrato(self):
        """Como a tela: o rascunho da nota preenche um contrato comum, que nao guarda a nota."""
        nota = self.nota_recebida(621, 3_150_000, "5922", quilos=30_000)
        d = self.api("GET", f"/invoices/{nota}/purchase-draft", empresa=self.f)
        lido = d["future_delivery"], (d["producer"] or {}).get("id"), d["quantity"], d["price_per_sack"]
        certo = "invoice", self.emitente, 30_000_000, 6_300
        if lido != certo:
            raise Parada(f"o rascunho diz {lido}, e não {certo}")
        contrato = self.api("POST", "/contracts", {
            **self.alvos[self.f]["comum"], "kind": "purchase", "partner_id": lido[1], "quantity": lido[2],
            "pricing": "fixed", "price_per_sack": lido[3], "payment_modality": "term", "payment_term_days": 30},
            empresa=self.f)["id"]
        self.contratos_da_nota.append(contrato)
        veio = self.termos(contrato)
        certo = [self.emitente, self.produto2[self.f][0], 30_000_000, 6_300]
        self.confere(N_CONTRATO, [] if veio[0] == "purchase" and veio[2:] == certo else [f"o contrato diz {veio}"],
                     str(veio))

    def nova_aviso(self):
        nota = self.nota_recebida(504, 1_330_000)
        self.sql("ALTER TABLE outbox.events ALTER COLUMN next_attempt_at SET DEFAULT now() + interval '1 day'")
        try:
            compra = self.abre_da_nota(504, 1_330_000, liga=False)
        finally:
            self.sql("ALTER TABLE outbox.events ALTER COLUMN next_attempt_at SET DEFAULT now()")
            self.sql("UPDATE outbox.events SET next_attempt_at = now() WHERE failed_at IS NULL "
                     f"AND next_attempt_at > now() + interval '12 hours' AND event_type <> '{LIGACAO}'")
        self.espera(120, "a entrada do insumo no estoque", lambda: self.conta_linhas(
            f"inventory.movements WHERE origin = 'input_purchase' AND origin_id = '{compra}'"))
        self.confere(N_AVISO, self.aviso_parado(), "um aviso na fila; a nota ainda sem ligação")

    def aviso_parado(self):
        veio = [self.conta_linhas(f"outbox.events WHERE event_type = '{LIGACAO}'"), self.conta_linhas(
            f"outbox.events WHERE event_type = '{LIGACAO}' AND attempts = 0 AND failed_at IS NULL"),
            self.ligada_a(self.nfes[504])]
        return [] if veio == [1, 1, (None, None)] else [f"(avisos, sem tentativa nem falha, ligação): {veio}"]

    # ---------- na volta ----------

    def volta_notas(self):
        """O retrato, com as notas e o contrato, ja foi comparado no primeiro item da volta."""
        produto, safra = self.produto2[self.f]
        codigos = [self.pede(self.f, "GET", c)[0] for c in (
            *(f"/invoices/{nota}" for nota in self.nfes.values()),
            *(f"/input-purchases/{compra}" for compra in self.compras_de_nfe.values()),
            f"/contracts/{self.contratos_da_nota[0]}", f"/tickets/{self.preso}", f"/tickets/{self.no_estoque}")]
        erros = [] if set(codigos) == {200} else [f"as páginas responderam {codigos}"]
        veio = self.retrato()
        erros += [f"{parte}: {self.no_fim_da_nova[parte]} -> {veio[parte]}" for parte in (
            "notas", "insumos das notas", "contratos da nota") if veio[parte] != self.no_fim_da_nova[parte]]
        if (linhas := self.conta_linhas(f"{TABELA} WHERE released_at IS NULL")) != len(self.compras_de_nfe):
            erros.append(f"{linhas} linhas para {len(self.compras_de_nfe)} compras de nota")
        erros += self.parado_no(TICKET_PRESO)
        erros += self.recusa("compra de grão da nota ligada", "invoice_operation_has_title", lambda: self.pede(
            self.f, "POST", "/purchases", {
                "producer_id": self.emitente, "product_id": produto, "harvest_id": safra, "quantity": T,
                "purchased_on": self.hoje.isoformat(), "spot_price": {}, "producer_note": "with_note",
                "fiscal_invoice_id": self.nfes[501]}))
        self.confere(V_NOTAS, erros, f"{len(codigos)} páginas 200; {linhas} compras de nota; grão, 422")

    def volta_aviso(self):
        self.sql(f"UPDATE outbox.events SET next_attempt_at = now() WHERE event_type = '{LIGACAO}'")
        time.sleep(30)
        erros = self.aviso_parado()
        if not self.sugere_a_propria(nota := self.api("GET", f"/invoices/{self.nfes[504]}", empresa=self.f)):
            erros.append(f"a página da nota sugere {nota['link_suggestion']}, e não a compra dela")
        self.confere(V_AVISO, erros, "meio minuto depois, igual; a página da nota sugere a própria compra")

    def volta_limites(self):
        """O que volta-r21.md diz que a volta aceita, para ninguem descobrir depois."""
        codigo, veio = self.relanca_preso()
        erros = [] if codigo == 200 else [f"relançar respondeu {codigo} {str(veio)[:200]}"]
        self.espera(120, "o ticket preso no estoque", lambda: self.ticket_lancado(self.f, self.preso))
        codigo, veio = self.liga(self.nfes[602], None)
        depois = self.ligada_a(self.nfes[602]), self.situacao("input_purchases", self.compras_de_nfe[602])
        if codigo != 200 or depois != ((None, None), "registered"):
            erros.append(f"desligar respondeu {codigo}; (ligação, compra): {depois}")
        self.confere(V_LIMITES, erros, "a carga entrou; a nota ficou sem ligação, e a compra como estava")

    def volta_exclui(self):
        """Com o armazenamento ligado, a tarefa de toda hora leva os XML do banco para ele, e sem ele a nota nao e
        mais lida: aqui eles voltam para o banco, como estavam."""
        self.sql("CREATE TABLE public.ensaio_notas AS "
                 "SELECT invoice_id, kind, content, storage_key FROM fiscal.invoice_files")
        try:
            super().volta_exclui()
        finally:
            self.sql("UPDATE fiscal.invoice_files f SET content = g.content, storage_key = g.storage_key "
                     "FROM public.ensaio_notas g WHERE g.invoice_id = f.invoice_id AND g.kind = f.kind")
            self.sql("DROP TABLE public.ensaio_notas")

    # ---------- ida de novo ----------

    def ida_aviso(self):
        self.espera_ligar(504)
        sobra = self.conta_linhas(f"outbox.events WHERE event_type = '{LIGACAO}'")
        self.confere(I_AVISO, [f"avisos na fila: {sobra}"] if sobra else [], "ligada; fila vazia")

    def ida_notas(self):
        erros = self.segura_nota(501) + self.segura_nota(504) + self.recusa_do_ticket()
        dela = self.api("GET", f"/invoices/{self.nfes[602]}", empresa=self.f)["input_purchase"] or {}
        if (dela.get("id"), dela.get("opened_from_note")) != (self.compras_de_nfe[602], True):
            erros.append(f"a nota desligada na volta diz {dela}")
        erros += self.recusa("segunda compra da nota desligada", TEM_COMPRA, lambda: self.compra_de(
            self.da_nota(self.nfes[602], 123_400)), input_purchase_id=self.compras_de_nfe[602])
        self.confere(I_NOTAS, erros, "doze recusas 422, com o id da compra ou do ticket")

    def ida_viagem(self):
        self.confere(I_VIAGEM, self.pergunta_da_venda(611, 612, 4_000_000, 700_000),
                     "409 com a compra da entrega, nada gravado; 201 confirmada")


r7.ESCRITAS["antiga"] += r7.rotas("post", "/partners")
r7.ESCRITAS["nova"] += (r7.rotas("post", "/invoices", "/contracts", "/tickets/{id}/revert", "/tickets/{id}/repost")
                        + r7.rotas("put", "/invoices/{id}/ticket") + r7.rotas("patch", "/invoices/{id}")
                        + r7.rotas("get", "/invoices/{id}/input-purchase-draft", "/invoices/{id}/purchase-draft"))
r7.ESCRITAS["volta"] += r7.rotas("post", "/tickets/{id}/repost") + r7.rotas("patch", "/invoices/{id}")


def autoteste_do_que_muda():
    e = Estado.__new__(Estado)
    e.f, e.preso, e.nfes, e.compras_de_nfe = "e", "t", {504: "n", 602: "v"}, {504: "c", 602: "d"}
    e.gravados = [("e", "", "", 1_000_000), ("outra", "", "", 9_000_000)]

    def foto(nota, *ligacao):
        return {COPIA: {nota: {"invoice_id": nota, "operation": ligacao[0], "operation_id": ligacao[1],
                               "source_version": 1, "updated_at": ""}}}

    solta, ligada = (None, None), ("input_purchase", "c")
    for nota, antes, depois, passa in (
            ("n", solta, ligada, True), ("n", solta, solta, True), ("n", solta, ("input_purchase", "d"), False),
            ("n", ("input_purchase", "d"), ligada, False), ("v", solta, ("input_purchase", "d"), False)):
        assert (not e.perdas(foto(nota, *antes), foto(nota, *depois))) == passa, (nota, antes, depois)

    def recusados(ticket, saldo):
        return {(0, "/tickets/refused?per_page=100"): (200, {"data": [
            {"ticket": {"id": ticket}, "balance_kg": saldo, "balance_after_kg": saldo}]})}

    def saldo(ticket):
        return e.sem_o_que_muda(recusados(ticket, "5000.5"))[0, "/tickets/refused?per_page=100"][1]["data"][0]

    assert (saldo("t")["balance_kg"], saldo("t")["balance_after_kg"], saldo("u")["balance_kg"]) == (
        "4000.5", "4000.5", "5000.5")

    def sugestao(nota, operacao, compra):
        veio = e.sem_o_que_muda({(0, f"/invoices/{nota}"): (200, {"data": {
            "operation": operacao, "link_suggestion": {"kind": "input_purchase", "id": compra}}})})
        return veio[0, f"/invoices/{nota}"][1]["data"]["link_suggestion"]

    assert sugestao("n", None, "c") is None
    assert sugestao("n", None, "d") and sugestao("n", "sale", "c") and sugestao("v", None, "d")


def autoteste():
    r9.autoteste_da_rede()
    r9.autoteste_da_comparacao()
    nomes = [nome for passos in r10.PASSOS.values() for nome, _ in passos]
    assert sorted(nomes) == sorted(r10.ITENS) and len(set(nomes)) == len(nomes) == ITENS_DO_10 + len(ITENS) == 28
    assert all(callable(getattr(Estado, passo)) for passos in r10.PASSOS.values() for _, passo in passos)
    dia = dt.date(2027, 1, 5)
    nota = r9.arvore.fromstring(xml_da_nota(dia, 602, 500_005, item_da_nota("5117", 1_000, "1.05"), cita=601))
    lido = {no.tag.split("}")[1]: no.text for no in nota.iter()}
    assert lido["refNFe"] == r9.chave_da_nota(dia, 601) and len(lido["refNFe"]) == 44
    assert (lido["vNF"], lido["CFOP"], lido["nNF"]) == ("5000.05", "5117", "602")
    autoteste_do_que_muda()
    print("autoteste 11: certo")


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        autoteste()
        sys.exit(0)
    r1.Comum.roda = r9.insiste(r1.Comum.roda)
    r7.Estado = Estado
    sys.exit(r7.principal())
