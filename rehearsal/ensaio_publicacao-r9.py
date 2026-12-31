#!/usr/bin/env python3
"""Ensaio 9: o 8 mais o que as chaves ligadas na versao grande gravam, a fixacao usada excluida, a pagina da
fazenda e o que entrou na 46c, na 47k, na 47t, na 48d, na 51e e na 51i. A imagem que nao baixou tenta de novo.
SO NA NUVEM.

  python3 ensaio_publicacao-r9.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r9.py --autoteste

Cada grupo de chave so roda se ela estiver ligada na nova. Ver LEIA-r9.md.
"""
import datetime as dt
import hashlib
import hmac
import importlib.util
import re
import sys
import uuid
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r8", Path(__file__).resolve().parent / "ensaio_publicacao-r8.py")
r8 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r8)
r7, r1 = r8.r7, r8.r7.r1
Parada, T, MOTIVO = r8.Parada, r8.T, r8.MOTIVO
APAGADO = "Removido a pedido do titular"

r7.NOVA = "b371276192898dc9d34f6b87cf1168aa11626019"
r7.VOLTA = "c41e37855bbc866ddc86a134a219d3b745275970"

FASES = ("nova", "volta", "ida")
GRUPOS = {
    "COMPANY_NEGATIVE_ACTIVE": ("negativo", (
        "nova: cargas da companhia recusadas antes são relançadas, e o estoque dela fica abaixo de zero",
        "volta: lê o estoque da companhia abaixo de zero, uma entrada soma, e saída e carga novas são recusadas",
        "ida de novo: mesmo saldo; a carga recusada na volta é relançada, e a saída à mão pede confirmação")),
    "MANUAL_APPROVAL_ACTIVE": ("aprovacao", (
        "nova: ticket digitado espera; o aprovado entra no estoque, o que espera e o recusado não",
        "volta: \"Relançar\" é recusado no que espera e no recusado, e corrigir não os põe no estoque",
        "ida de novo: o que esperava é aprovado, com a correção da volta, e entra uma vez; o recusado fica fora")),
    "CONTRACTS_BY_VALUE_OPEN": ("valor", (
        "nova: contrato por valor cadastrado, e a carga ligada a ele soma em reais",
        "volta: lê o contrato por valor igual, soma outra carga, e não cadastra nem altera um",
        "ida de novo: o contrato por valor traz a carga da volta e volta a ser alterado")),
    "QUANTITY_OR_VALUE_OPEN": ("formulario", (
        "nova: formulário com \"Quantidade ou valor\" imprime o contrato por valor",
        "volta: o mesmo formulário imprime o contrato por valor")),
    "REVERSAL_REASON_REQUIRED": ("motivo", (
        "nova: lançamento do extrato só é desfeito com motivo",
        "volta: o extrato mostra só o que vale, e um lançamento é desfeito sem motivo, como hoje",
        "ida de novo: o motivo continua lá, e o desfeito na volta aparece sem motivo")),
    "CUSTOMER_CREDIT_ACTIVE": ("credito", (
        "nova: um crédito do cliente é usado em outra conta e outro é devolvido em parte",
        "volta: mostra o que resta de cada crédito, e lá o uso e a devolução não se desfazem",
        "ida de novo: o uso e a devolução são desfeitos, e os créditos voltam inteiros")),
}
FIXACAO = (
    "nova: com corretor por percentual, a fixação usada é excluída, a carga espera preço e é fixada de novo",
    "volta: lê a comissão estornada, e também exclui a fixação usada e fixa a carga de novo",
    "ida de novo: vale a fixação da volta, e as duas comissões estornadas dizem que foi pela fixação")
FAZENDA = (
    "nova: a fazenda vê a saída do grão dela na cerealista, lançada ainda na antiga",
    "volta: a página da fazenda não existe, e a saída do grão dela é lançada como hoje",
    "ida de novo: a fazenda vê também a saída lançada na volta")
MES = (
    "nova: pagamento a funcionário é recusado em mês fechado e aceito em mês aberto",
    "volta: o pagamento aparece igual, e lá um prêmio em mês fechado entra, como hoje",
    "ida de novo: os dois aparecem, e o do mês fechado não se cancela")
GUIAS = (
    "nova: \"Compras à espera de nota\" soma igual à guia do imposto",
    "volta: a guia tem o mesmo valor, e uma compra digitada lá entra nela",
    "ida de novo: a compra da volta também espera a nota, e o bloco soma igual à guia")
SEMENTE = (
    "nova: semente cadastrada com o peso da embalagem",
    "volta: a semente muda de nome, e o peso não aparece",
    "ida de novo: a semente tem o nome da volta e o peso da nova")
CHAVE = (
    "nova: chave de integração com uma permissão que a volta não conhece",
    "volta: as permissões da chave mudam, e a que ela não conhece fica",
    "ida de novo: a chave tem a permissão da nova e a da volta")
RETIRADAS = (
    "nova: saída da companhia sem venda fica registrada, com o motivo ou à espera dele",
    "volta: desfazer o ticket desfaz a retirada, excluir quem recebeu apaga o motivo, e venda cancelada lá não entra",
    "ida de novo: a desfeita sai do total, e a que esperava é respondida")
NAVEGADOR = (
    "nova: a entrada grava o cookie do navegador, e no banco fica só o hash dele",
    "volta: a sessão da nova vale, e a pessoa entra com esse cookie, que lá ninguém grava",
    "ida de novo: a sessão da volta vale, e o navegador é o mesmo de antes")
LISTA_GUIAS = (
    "nova: a lista de guias do mês soma igual à guia do imposto",
    "volta: gravar compra lá não muda a guia anotada em cada retenção, nem a compra de cada estorno",
    "ida de novo: a lista de guias soma com a compra da volta")
RECEBIMENTO = (
    "nova: a compra de um insumo entra no estoque com o recebimento vazio, que nenhuma compra manda ainda",
    "volta: lê essa entrada e a desfaz, e a compra fica cancelada, como hoje",
    "ida de novo: a compra continua cancelada, e nem a entrada nem o estorno têm recebimento")
REMOVIDO = (
    "nova: contrato só é removido com o motivo, e fica em \"Removidos\"",
    "volta: o contrato removido não aparece, e o motivo e a via assinada continuam no banco",
    "ida de novo: ele está em \"Removidos\" com o motivo, e volta para a lista com a via assinada")
OUTRA_SAFRA = (
    "nova: saída relançada em outra safra só entra com o motivo, que fica no histórico",
    "volta: a troca de safra é feita sem motivo, como hoje, e o motivo dado na nova continua no histórico",
    "ida de novo: a saída trocada na volta está na outra safra, e só sai dela com o motivo")
# (linha em que entrou, a migracao que diz se a nova a tem, os grupos dela)
POR_LINHA = (
    ("46c", "inventory/migrations/20270310110000_add_products_package_grams",
     {"mes": MES, "guias": GUIAS, "semente": SEMENTE, "chave": CHAVE}),
    ("47k", "auth/migrations/20270311110000_add_sessions_device_hash",
     {"retiradas": RETIRADAS, "navegador": NAVEGADOR}),
    ("47t", "finance/migrations/20270309100000_add_withholding_guides", {"lista_guias": LISTA_GUIAS}),
    ("48d", "inventory/migrations/20270312100000_add_movements_input_receipt", {"recebimento": RECEBIMENTO}),
    ("51e", "finance/migrations/20270310100000_add_contracts_removal_reason", {"removido": REMOVIDO}))
SAIDAS, CAPACIDADE = "/movements/at-grain-merchants", "/finance/reports/receiving-capacity"
TROCA = "motivo da troca de safra"
# o que entrou sem migracao: (grupo, itens, o texto que diz se a nova o tem, onde ele esta)
POR_TEXTO = (("fazenda", FAZENDA, f'"{SAIDAS}"', "backend/openapi.json"),
             ("outra_safra", OUTRA_SAFRA, TROCA, "backend/crates/weighing/src"))
A_ESPERA, SEM_SALARIO = "/purchase-withholdings/waiting-for-note", "title_without_salary:read"
SEM_VENDA, GUIAS_DO_MES = "/company-withdrawals", "/purchase-withholdings/guides"
PREMIO, RETIDO, EMBALAGEM = 50_000, 3_000, 20_000  # R$ 500,00; 1,5% de uma compra de R$ 2.000,00; 20 kg
V_PAGINAS = "volta: as páginas e listas do que as chaves gravaram abrem"
VALOR, SACA_FIXA = 5_000_000, 13_000  # centavos: contrato de R$ 50.000,00 a R$ 130,00 a saca
A_FIXAR, SACAS = 18 * T, 300  # a carga do contrato a fixar; a comissao e de 1%
FORMULARIO = {
    "format": 1, "kind": "document", "data_source": "sale_contract", "partner_role": "buyer", "free_fields": [],
    "body": [{"type": "paragraph", "align": "left", "content": [
        {"type": "text", "text": "Combinado: "}, {"type": "variable", "key": "contract.quantity_or_value"}]}],
    "signatures": None,
}

TENTATIVAS, ESPERA = 3, 60  # segundos
REDE = re.compile(r"unexpected status|(?<![\w.:])(?:429|50[234])(?![\w:]|\.\d)|TLS handshake timeout|i/o timeout|"
                  r"connection reset|ECONNRESET", re.I)
COMPILACAO = re.compile(r"could not compile|build failed|Failed to compile|Type error:")
DEFINICAO = re.compile(rf"const ({'|'.join(GRUPOS)})\s*:\s*bool\s*=\s*(true|false);")
ID = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}")


def ligadas(texto):
    """{chave: "ligado" | "desligado"}. A que saiu do codigo ficou ligada para sempre."""
    return {chave: "ligado" for chave in GRUPOS} | {
        chave: "ligado" if valor == "true" else "desligado" for chave, valor in DEFINICAO.findall(texto)}


def baixa_imagem(comando):
    return comando[:2] == ["docker", "build"] or (
        comando[:2] == ["docker", "compose"] and ("up" in comando or "run" in comando))


def insiste(roda):
    """Registro de imagens ou rede fora do ar: tenta de novo, e diz. Erro de compilacao para na hora."""
    def com_tentativas(self, comando, **resto):
        for tentativa in range(1, TENTATIVAS + 1):
            try:
                return roda(self, comando, **resto)
            except Parada as erro:
                texto, registro = str(erro), resto.get("registro")
                if tentativa == TENTATIVAS or not baixa_imagem(comando) or not (
                        " saiu com " in texto and REDE.search(texto)):
                    raise
                if COMPILACAO.search((self.pasta / "logs" / registro).read_text(encoding="utf-8")
                                     if registro else texto):
                    raise
                linha = [linha for linha in texto.splitlines() if REDE.search(linha)][-1].strip()
                self.nota(f"{registro or 'compose'}: tentativa {tentativa} de {TENTATIVAS} caiu no registro de imagens "
                          f"ou na rede; de novo em {ESPERA} s: {linha[:300]}")
                r1.PARAR.wait(ESPERA)
    return com_tentativas


class Estado(r8.Estado):
    def prepara(self):
        super().prepara()
        self.grupos = [("fixacao", FIXACAO)]
        for nome, itens, texto, onde in POR_TEXTO:
            if r7.git("grep", "-qF", texto, r1.NOVA, "--", onde).returncode == 0:
                self.grupos.append((nome, itens))
            else:
                self.nota(f"{texto} não existe na nova: parte pulada: {nome}")
        for linha, marca, grupos in POR_LINHA:
            if r7.git("cat-file", "-e", f"{r1.NOVA}:backend/crates/{marca}.up.sql").returncode == 0:
                self.grupos += grupos.items()
            else:
                self.nota(f"o que entrou na {linha} não existe na nova: partes puladas: {', '.join(grupos)}")
        for chave, (nome, itens) in GRUPOS.items():
            if self.ligada(chave) and (nome != "formulario" or self.ligada("CONTRACTS_BY_VALUE_OPEN")):
                self.grupos.append((nome, itens))
                self.nota(f"interruptor {chave} na nova: ligado: provado no ensaio 9")
            else:
                self.nota(f"interruptor {chave} na nova: {self.chaves[chave]}: parte pulada")
        for item in [item for _, itens in self.grupos for item in itens] + [V_PAGINAS]:
            self.planeja(self.item(item))
        self.escreve()

    def ligada(self, chave):
        return self.chaves[chave] == "ligado"

    def nota(self, texto):
        if not (texto.endswith("nenhuma prova escrita") and texto.split()[1] in GRUPOS):
            super().nota(texto)

    def fase(self, n):
        """Um erro na nova derruba o grupo inteiro; na volta e na ida de novo, so o item dele."""
        for nome, itens in self.grupos:
            if n < len(itens) and itens[n] not in self.recusadas:
                self.tenta(itens if n == 0 else itens[n:n + 1], getattr(self, f"{FASES[n]}_{nome}"))

    # ---------- o que as chaves mudam nos ensaios de antes ----------

    def manual(self, placa, bruto, aprova=True, **mais):
        """Com a aprovacao ligada o ticket digitado espera; quem so o quer no estoque o aprova aqui."""
        ticket = super().manual(placa, bruto, **mais)
        if aprova:
            self.aprova_se_espera(ticket)
        return ticket

    def aprova_se_espera(self, ticket):
        if self.aprovacao(ticket).get("status") == "waiting":
            self.decide(ticket, "approve")

    def espera_estoque(self, qual, situacao):
        """A carga de soja que o ensaio 7 ve recusada entra, com a companhia podendo ficar abaixo de zero."""
        if qual == getattr(self, "soja", None) and self.ligada("COMPANY_NEGATIVE_ACTIVE"):
            situacao = "posted"
        return super().espera_estoque(qual, situacao)

    # ---------- a ordem ----------

    def cria_dados(self):
        mes = super().cria_dados()
        for nomes, passo in ((("negativo",), self.prepara_cevada), (("fazenda",), self.prepara_vinculo),
                             (("fixacao", "aprovacao", "valor", "formulario", "retiradas", "removido", "outra_safra"),
                              self.prepara_sorgo)):
            itens = [item for nome, itens in self.grupos if nome in nomes for item in itens]
            if itens:
                self.tenta(itens, passo)
        return mes

    def grava_na_nova(self):
        super().grava_na_nova()
        self.fase(0)
        self.tenta([V_PAGINAS], self.guarda_paginas)

    def confere_volta(self):
        if V_PAGINAS not in self.recusadas:
            self.tenta([V_PAGINAS], self.volta_paginas)  # antes de a volta gravar qualquer coisa
        super().confere_volta()
        self.fase(1)

    def prova_recusa(self):
        self.fase(2)
        super().prova_recusa()  # por ultimo: ela poe a antiga pura no lugar

    # ---------- na antiga ----------

    def grao(self, nome, cultura):
        self.produtos[cultura] = self.api("POST", "/products", {
            "name": nome, "category": "grain", "subcategory": cultura, "unit": "kilogram"}, empresa=self.f)["id"]
        return self.produtos[cultura]

    def prepara_cevada(self):
        """Sem estoque nenhum: a antiga recusa as duas cargas, de 10 e de 6 toneladas."""
        cevada = self.grao("Cevada inventada", "barley")
        self.sql("INSERT INTO weighing.product_aliases (id, company_id, scale_id, external_id, name, normalized_name, "
                 f"product_id, created_at) VALUES ('{uuid.uuid4()}', '{self.f}', '{self.balanca}', 'barley', 'barley', "
                 f"'barley', '{cevada}', now())")
        self.presas = [self.balanca_manda("barley", "outbound", bruto) for bruto in (25_000, 21_000)]
        for carga in self.presas:
            self.espera_estoque(carga, "rejected")

    def prepara_sorgo(self):
        sorgo, dias = self.grao("Sorgo inventado", "sorghum"), dt.timedelta(days=60)
        self.safras["sorghum"] = self.api("POST", "/harvests", {
            "name": "Sorgo em aberto", "crop": "sorghum", "starts_on": (self.hoje - dias).isoformat(),
            "ends_on": (self.hoje + dias).isoformat()}, empresa=self.f)["id"]
        self.safra_de_antes = self.api("POST", "/harvests", {
            "name": "Sorgo de antes", "crop": "sorghum", "starts_on": (self.hoje - 3 * dias).isoformat(),
            "ends_on": (self.hoje - dias - dt.timedelta(days=1)).isoformat()}, empresa=self.f)["id"]
        for safra, gramas in ((self.safras["sorghum"], 100 * T), (self.safra_de_antes, 20 * T)):
            self.movimento("adjustment", gramas, safra=safra, produto=sorgo, direction="increase",
                           reason="Contagem inventada de sorgo")

    def prepara_vinculo(self):
        """A fazenda ligada ao cadastro dela na cerealista, com 5 t guardadas e uma saida de 2 t."""
        self.da_fazenda = self.api("POST", "/partners", {
            "name": "Fazenda Exemplo", "types": ["producer"], "document": "12.345.678/0001-95"}, empresa=self.f)["id"]
        self.api("POST", "/company-links", {"farm_company_id": self.fazenda, "partner_id": self.da_fazenda},
                 empresa=self.f)
        self.movimento("entry", 5 * T, dono=self.da_fazenda)
        self.movimento("exit", 2 * T, dono=self.da_fazenda)

    # ---------- a fazenda ve o grao dela saindo da cerealista ----------

    def confere_saidas(self, *certas):
        veio = [(la["status"], la["recent_count"], [saida["quantity"] for saida in la["lines"]])
                for la in self.api("GET", SAIDAS, empresa=self.fazenda)]
        certo = [("ok", len(certas), list(certas))]
        return [] if veio == certo else [f"(situação, em 7 dias, gramas): {veio}, e não {certo}"]

    def nova_fazenda(self):
        self.confere(FAZENDA[0], self.confere_saidas(2 * T), "uma cerealista, uma saída, 2 t")

    def volta_fazenda(self):
        codigo = self.pede(self.fazenda, "GET", SAIDAS)[0]
        self.movimento("exit", T, dono=self.da_fazenda)
        self.confere(FAZENDA[1], [] if codigo == 400 else [f"o endereço da página respondeu {codigo}"],
                     "400 no endereço; saída de 1 t lançada")

    def ida_fazenda(self):
        self.confere(FAZENDA[2], self.confere_saidas(T, 2 * T), "duas saídas, 1 t e 2 t")

    # ---------- pagamento a funcionario, com o mes passado fechado desde a antiga ----------

    def premio(self, mes):
        e = self.empresas[0]
        return self.pede(e, "POST", "/employee-payments", {
            "employee_id": self.premiado, "kind": "bonus", "reference_month": mes, "amount": PREMIO,
            "category_id": self.alvos[e]["despesa"], "due_on": self.hoje.isoformat()})

    def confere_premios(self, *meses):
        """{mes: pagamento} do funcionario, e o que nao bate."""
        lista = self.api("GET", f"/employee-payments?employee_id={self.premiado}&per_page=100",
                         empresa=self.empresas[0])
        veio = sorted((p["reference_month"], p["amount"], p["status"]) for p in lista)
        certo = sorted((mes, PREMIO, "registered") for mes in meses)
        return {p["reference_month"]: p["id"] for p in lista}, [] if veio == certo else [
            f"pagamentos: {veio}, e não {certo}"]

    def nova_mes(self):
        self.este_mes = f"{self.hoje:%Y-%m}"
        self.premiado = self.pessoa_nova("Funcionário Exemplo Premiado", "employee", self.empresas[0])
        erros = self.recusado("mês fechado", "period_closed", lambda: self.premio(self.mes))
        codigo = self.premio(self.este_mes)[0]
        if codigo != 201:
            erros.append(f"mês aberto respondeu {codigo}")
        self.confere(MES[0], erros + self.confere_premios(self.este_mes)[1], "422 period_closed; no mês aberto, 201")

    def volta_mes(self):
        erros = self.confere_premios(self.este_mes)[1]
        codigo = self.premio(self.mes)[0]
        if codigo != 201:
            erros.append(f"mês fechado respondeu {codigo}")
        self.confere(MES[1], erros + self.confere_premios(self.mes, self.este_mes)[1], "o da nova; no mês fechado, 201")

    def ida_mes(self):
        pagos, erros = self.confere_premios(self.mes, self.este_mes)
        erros += self.recusado("cancelar", "period_closed", lambda: self.pede(
            self.empresas[0], "POST", f"/employee-payments/{pagos[self.mes]}/cancel"))
        self.confere(MES[2], erros, "os dois; cancelar o do mês fechado, 422 period_closed")

    # ---------- a guia do imposto e as compras a espera de nota ----------

    def confere_guia(self, compras):
        """O bloco, as compras dele, o aviso na guia e a guia. A compra do ensaio 7 e a unica com imposto na nova."""
        bloco = self.pede_ok(self.f, "GET", A_ESPERA)
        if len(bloco["data"]) != 1:
            return [f"{len(bloco['data'])} guias no bloco, e não uma"]
        guia, total = bloco["data"][0], bloco["meta"]
        self.guia = guia["title_id"]
        lista = self.api("GET", f"{A_ESPERA}/purchases?title_id={self.guia}&per_page=100", empresa=self.f)
        self.na_guia = lista[0]["purchase_id"]
        conta = self.api("GET", f"/titles/{self.guia}", empresa=self.f)
        aviso = conta.get("waiting_for_note") or {}
        contagens = [guia["purchases_count"], total["purchases_count"], len(lista), aviso.get("purchases_count")]
        valores = [guia["amount"], total["amount"], sum(c["amount"] for c in lista), aviso.get("amount"),
                   conta["open_amount"]]
        if (contagens, valores) == ([compras] * 4, [compras * RETIDO] * 5):
            return []
        return [f"bloco, total, lista e aviso têm {contagens} compras, e não {compras}; com a guia, {valores} centavos"]

    def valor_da_guia(self):
        return self.api("GET", f"/titles/{self.guia}", empresa=self.f)["open_amount"]

    def nova_guias(self):
        self.confere(GUIAS[0], self.confere_guia(1), "uma compra, R$ 30,00 em todos")

    def volta_guias(self):
        veio = self.pede(self.f, "GET", A_ESPERA)[0], self.valor_da_guia()
        erros = [] if veio == (404, RETIDO) else [f"(endereço do bloco, valor da guia): {veio}"]
        produtor = self.api("GET", f"/purchases/{self.na_guia}", empresa=self.f)["producer_id"]
        self.compra(produtor, producer_note="note_to_come")
        self.espera(120, "a compra da volta na guia", lambda: self.valor_da_guia() == 2 * RETIDO)
        self.confere(GUIAS[1], erros, "o bloco não existe; guia de R$ 30,00, e R$ 60,00 com a compra de lá")

    def ida_guias(self):
        self.confere(GUIAS[2], self.confere_guia(2), "duas compras, R$ 60,00 em todos")

    # ---------- a lista de guias do mes, e as duas colunas que so a nova conhece ----------

    def confere_lista_guias(self, compras):
        veio = self.pede_ok(self.f, "GET", f"{GUIAS_DO_MES}?from={self.hoje:%Y-%m}-01&to={self.hoje}")
        numeros = ("title_id", "number", "original", "reversed", "paid", "open", "difference")
        linhas, total = [[guia[n] for n in numeros] for guia in veio["data"]], veio["meta"]
        valor = compras * RETIDO
        certo = [[self.guia, 1, valor, 0, 0, valor, 0]], {
            "in_force": valor, "paid": 0, "open": valor, "count": 1, "reversed_count": 0}
        return [] if (linhas, total) == certo else [f"(guias, total): {(linhas, total)}, e não {certo}"]

    def anotadas(self):
        """A guia de cada retencao e a compra de cada estorno; vazias enquanto nenhuma versao as grava."""
        return dict(self.sql(
            "SELECT 'retencao ' || purchase_id || ' ' || tax_id, coalesce(guide_title_id::text, '') "
            "FROM finance.purchase_withholdings UNION ALL "
            "SELECT 'estorno ' || id, coalesce(purchase_id::text, '') FROM finance.offsets"))

    def nova_lista_guias(self):
        self.na_nova = self.anotadas()
        self.confere(LISTA_GUIAS[0], self.confere_lista_guias(1), "uma guia, R$ 30,00 em aberto")

    def volta_lista_guias(self):
        codigo, veio = self.pede(self.f, "GET", GUIAS_DO_MES)[0], self.anotadas()
        erros = [] if codigo == 404 else [f"o endereço da lista respondeu {codigo}"]
        mudou = sum(veio.get(linha) != valor for linha, valor in self.na_nova.items())
        if mudou:
            erros.append(f"{mudou} linha(s) mudaram ou sumiram")
        self.confere(LISTA_GUIAS[1], erros, f"404 no endereço; {len(self.na_nova)} linhas iguais")

    def ida_lista_guias(self):
        self.confere(LISTA_GUIAS[2], self.confere_lista_guias(2), "uma guia, R$ 60,00 em aberto")

    # ---------- saida da companhia sem venda ----------

    def sai_sem_venda(self, placa, bruto, **motivo):
        """Ticket de saida sem comprador, com a venda dele cancelada: com o motivo, ou sem."""
        ticket, venda = self.saida_de_sorgo(placa, bruto)
        self.pede_ok(self.f, "POST", f"/sales/{venda}/cancel", motivo or None)
        return ticket

    def confere_no_banco(self, **certas):
        """A volta nao mostra as retiradas: aqui, (situacao, motivo) da doada e da que espera."""
        veio = {ticket: (situacao, motivo) for ticket, situacao, motivo in self.sql(
            "SELECT ticket_id, status, coalesce(reason, '') FROM finance.company_withdrawals "
            f"WHERE company_id = '{self.f}'")}
        certo = {self.doada: certas["doada"], self.sem_resposta: ("waiting", "")}
        return [] if veio == certo else [f"retiradas: {sorted(veio.values())}, e não {sorted(certo.values())}"]

    def confere_sem_venda(self, filtro, *certas):
        """(ticket, situacao, para que, motivo, gramas) de cada uma da lista, e as gramas do total, que so conta a
        desfeita quando a lista e so delas."""
        veio = self.pede_ok(self.f, "GET", f"{SEM_VENDA}?per_page=100{filtro}")
        linhas = sorted([r["ticket_id"], r["status"], r["purpose"] or "", r["reason"] or "", r["quantity"]]
                        for r in veio["data"])
        soma, certo = veio["meta"]["totals"]["quantity"], sorted(map(list, certas))
        contam = sum(c[-1] for c in certo if filtro or c[1] != "undone")
        self.da_lista = {r["ticket_id"]: r for r in veio["data"]}
        return [] if (linhas, soma) == (certo, contam) else [
            f"lista{filtro}: {[linha[1:] for linha in linhas]}, total {soma} g, e não {[c[1:] for c in certo]}, "
            f"total {contam} g"]

    def nova_retiradas(self):
        self.recebeu = self.pessoa_nova("Comunidade Exemplo", "customer", self.f)
        self.doada = self.sai_sem_venda("MNO7P34", 19_000, purpose="donation", reason=MOTIVO,
                                        recipient_id=self.recebeu)
        self.sem_resposta = self.sai_sem_venda("MNO8P34", 21_000)
        erros = self.confere_sem_venda("", (self.doada, "answered", "donation", MOTIVO, 4 * T),
                                       (self.sem_resposta, "waiting", "", "", 6 * T))
        self.confere(RETIRADAS[0], erros + self.confere_no_banco(doada=("answered", MOTIVO)),
                     "4 t doadas, com motivo, e 6 t à espera; total 10 t")

    def volta_retiradas(self):
        erros = self.confere_no_banco(doada=("answered", MOTIVO))
        self.sai_sem_venda("MNO9P34", 17_000)
        self.pede_desfazer(self.doada, "feito")
        self.espera(120, "a retirada desfeita", lambda: not self.confere_no_banco(doada=("undone", MOTIVO)))
        for metodo, caminho in (("DELETE", ""), ("POST", "/purge")):
            self.pede_ok(self.f, metodo, f"/partners/{self.recebeu}{caminho}")
        self.espera(120, "o motivo apagado", lambda: not self.confere_no_banco(doada=("undone", APAGADO)))
        self.confere(RETIRADAS[1], erros, "a doada desfeita e sem o motivo; a que espera igual; a de lá fora")

    def ida_retiradas(self):
        desfeita = self.doada, "undone", "donation", APAGADO, 4 * T
        erros = self.confere_sem_venda("&status=undone", desfeita)
        erros += self.confere_sem_venda("", desfeita, (self.sem_resposta, "waiting", "", "", 6 * T))
        linha = self.da_lista[self.sem_resposta]
        self.pede_ok(self.f, "PATCH", f"{SEM_VENDA}/{linha['id']}", {
            "version": linha["version"], "purpose": "own_use", "reason": MOTIVO})
        erros += self.confere_sem_venda("", desfeita, (self.sem_resposta, "answered", "own_use", MOTIVO, 6 * T))
        self.confere(RETIRADAS[2], erros, "as duas na lista, total de 6 t; a de 6 t respondida como uso próprio")

    # ---------- entrada com o cookie do navegador ----------

    def com_cookie(self, cookie, pedido):
        dono, self.sessao = self.sessao, cookie
        try:
            return pedido()
        finally:
            self.sessao = dono

    def entra_de_novo(self, navegador=None):
        """A pessoa do ensaio entra outra vez: a sessao, o cookie do navegador e o que ficou dele no banco."""
        contato = {"contact": "pessoa@ensaio.invalid"}
        self.com_cookie(None, lambda: self.api("POST", "/auth/codes", contato, aceita=(202,)))
        guardado = self.espera(60, "o código de entrada no banco", lambda: self.sql(
            f"SELECT code_hash FROM auth.login_codes WHERE user_id = '{self.pessoa}' AND used_at IS NULL "
            "ORDER BY created_at DESC LIMIT 1"))[0][0]
        codigo = next((c for c in (f"{n:06d}" for n in range(1_000_000)) if hmac.new(
            self.chave_dos_codigos, c.encode(), hashlib.sha256).hexdigest() == guardado), None)
        if codigo is None:
            raise Parada("nenhum código de 6 dígitos bate com o guardado")
        _, cabeca, corpo = self.com_cookie(navegador and f"device={navegador}", lambda: self.api(
            "POST", "/auth/sessions", {**contato, "code": codigo}, inteiro=True))
        cookies = dict(c.split(";")[0].split("=", 1) for c in cabeca.get_all("Set-Cookie"))
        self.segredos += cookies.values()  # antes de qualquer nota: eles nao podem ir para o log
        no_banco = self.sql("SELECT id, coalesce(device_hash, '') FROM auth.sessions "
                            f"WHERE id = '{corpo['data']['id']}'")[0][1]
        return f"session={cookies['session']}", cookies.get("device"), no_banco

    def confere_sessao(self, sessao, de):
        lista = self.com_cookie(sessao, lambda: self.api("GET", "/auth/sessions?per_page=100"))
        return [] if sum(s["current"] for s in lista) == 1 else [f"a sessão {de} não é a da lista"]

    def nova_navegador(self):
        self.sessao_da_nova, self.navegador, no_banco = self.entra_de_novo()
        certo = self.navegador and hashlib.sha256(self.navegador.encode()).hexdigest()
        erros = [] if certo and no_banco == certo else [
            f"veio o cookie do navegador: {bool(self.navegador)}; o hash dele no banco: {no_banco == certo}"]
        self.confere(NAVEGADOR[0], erros + self.confere_sessao(self.sessao_da_nova, "da nova"),
                     "o cookie veio, e o banco tem o hash dele")

    def volta_navegador(self):
        erros = self.confere_sessao(self.sessao_da_nova, "da nova")
        self.sessao_da_volta, navegador, no_banco = self.entra_de_novo(self.navegador)
        if navegador or no_banco:
            erros.append(f"cookie novo do navegador: {bool(navegador)}; hash no banco: {bool(no_banco)}")
        self.confere(NAVEGADOR[1], erros + self.confere_sessao(self.sessao_da_volta, "da volta"),
                     "as duas sessões valem; a da volta sem hash do navegador")

    def ida_navegador(self):
        erros = self.confere_sessao(self.sessao_da_volta, "da volta")
        _, navegador, no_banco = self.entra_de_novo(self.navegador)
        iguais = navegador == self.navegador, no_banco == hashlib.sha256(self.navegador.encode()).hexdigest()
        if iguais != (True, True):
            erros.append(f"(mesmo cookie, mesmo hash): {iguais}")
        self.confere(NAVEGADOR[2], erros, "a sessão da volta vale; mesmo cookie e mesmo hash")

    # ---------- peso da embalagem da semente ----------

    def confere_semente(self, nome, peso):
        s = self.api("GET", f"/products/{self.semente}", empresa=self.f)
        veio = s["name"], s.get("package_grams")
        return [] if veio == (nome, peso) else [f"(nome, gramas): {veio}, e não {(nome, peso)}"]

    def nova_semente(self):
        self.semente = self.api("POST", "/products", {
            "name": "Semente inventada", "category": "seed", "subcategory": "wheat", "unit": "kilogram",
            "package_grams": EMBALAGEM}, empresa=self.f)["id"]
        self.confere(SEMENTE[0], self.confere_semente("Semente inventada", EMBALAGEM), "20 kg")

    def volta_semente(self):
        erros = self.confere_semente("Semente inventada", None)
        self.pede_ok(self.f, "PATCH", f"/products/{self.semente}", {"name": "Semente da volta"})
        self.confere(SEMENTE[1], erros + self.confere_semente("Semente da volta", None), "nome novo, sem o peso")

    def ida_semente(self):
        self.confere(SEMENTE[2], self.confere_semente("Semente da volta", EMBALAGEM), "nome da volta e 20 kg")

    # ---------- entrada de insumo, com o recebimento vazio ----------

    def situacao_da_compra(self):
        return self.api("GET", f"/input-purchases/{self.compra_de_insumo}", empresa=self.f)["status"]

    def confere_entrada(self, desfeita):
        """A compra, a pagina da entrada dela e o saldo do insumo; no banco, o recebimento dela e o do estorno."""
        m = self.api("GET", f"/movements/{self.do_insumo}", empresa=self.f)
        saldo = self.sql("SELECT coalesce(sum(quantity), 0) FROM inventory.stock_balances "
                         f"WHERE product_id = '{self.insumo}'")[0][0]
        recebimentos = [vazio for _, vazio in self.sql(
            "SELECT id, coalesce(input_receipt_id::text, '') FROM inventory.movements "
            f"WHERE '{self.do_insumo}' IN (id, origin_id)")]
        veio = self.situacao_da_compra(), m["kind"], bool(m["reversed_by_id"]), int(saldo), recebimentos
        certo = ("canceled", "entry", True, 0, ["", ""]) if desfeita else ("registered", "entry", False, T, [""])
        return [] if veio == certo else [f"(compra, tipo, desfeita, gramas, recebimentos): {veio}, e não {certo}"]

    def nova_recebimento(self):
        self.insumo = self.api("POST", "/products", {
            "name": "Semente recebida", "category": "seed", "subcategory": "wheat", "unit": "kilogram"},
            empresa=self.f)["id"]
        despesa = self.api("POST", "/categories", {"name": "Insumos inventados", "kind": "expense"},
                           empresa=self.f)["id"]
        self.compra_de_insumo = self.api("POST", "/input-purchases", {
            "supplier_id": self.pessoa_nova("Fornecedor Exemplo", "supplier", self.f), "category_id": despesa,
            "purchased_on": self.hoje.isoformat(), "items": [
                {"product_id": self.insumo, "quantity": T, "cost": 100_000}],
            "installments": [{"due_on": self.hoje.isoformat(), "amount": 100_000}]}, empresa=self.f)["id"]
        self.do_insumo = self.espera(120, "a entrada do insumo no estoque", lambda: self.sql(
            "SELECT id FROM inventory.movements WHERE origin = 'input_purchase' "
            f"AND origin_id = '{self.compra_de_insumo}'"))[0][0]
        self.confere(RECEBIMENTO[0], self.confere_entrada(False), "compra registrada; 1 t no estoque, sem recebimento")

    def volta_recebimento(self):
        erros = self.confere_entrada(False)
        self.pede_ok(self.f, "POST", f"/movements/{self.do_insumo}/reverse", {})
        self.espera(120, "a compra de insumo cancelada", lambda: self.situacao_da_compra() == "canceled")
        self.confere(RECEBIMENTO[1], erros + self.confere_entrada(True),
                     "1 t lida; desfeita, saldo zero, compra cancelada")

    def ida_recebimento(self):
        self.confere(RECEBIMENTO[2], self.confere_entrada(True), "cancelada, saldo zero; os dois sem recebimento")

    # ---------- contrato removido com o motivo ----------

    def contratos(self, mais=""):
        return {c["id"]: c for c in self.api("GET", f"/contracts?per_page=100{mais}", empresa=self.f)}

    def confere_removido(self):
        c = self.contratos("&status=removed").get(self.engano, {})
        veio = self.engano in self.contratos(), c.get("removal_reason"), bool(c.get("removed_by_name"))
        return [] if veio == (False, MOTIVO, True) else [f"(na lista, motivo em \"Removidos\", com o nome): {veio}"]

    def nova_removido(self):
        """A via assinada entra no banco sem o arquivo: no ensaio nao ha onde guarda-lo."""
        self.engano = self.api("POST", "/contracts", self.venda_de_sorgo(
            quantity=12 * T, pricing="fixed", price_per_sack=SACA_FIXA, payment_modality="on_delivery"),
            empresa=self.f)["id"]
        self.sql("INSERT INTO finance.contract_attachments (id, company_id, contract_id, kind, content_type, "
                 f"size_bytes, sha256, uploaded_by, uploaded_at) VALUES ('{uuid.uuid4()}', '{self.f}', "
                 f"'{self.engano}', 'document', 'application/pdf', 1000, '{'a' * 64}', '{self.pessoa}', now())")
        caminho = f"/contracts/{self.engano}"
        erros = self.recusado("sem motivo", "Informe o motivo, com pelo menos 10 caracteres.",
                              lambda: self.pede(self.f, "DELETE", caminho))
        self.pede_ok(self.f, "DELETE", caminho, {"reason": MOTIVO})
        self.confere(REMOVIDO[0], erros + self.confere_removido(), "422 sem motivo; com ele, em \"Removidos\"")

    def volta_removido(self):
        veio = self.pede(self.f, "GET", f"/contracts/{self.engano}")[0], self.engano in self.contratos(), self.sql(
            "SELECT c.removal_reason, count(a.id) FROM finance.contracts c LEFT JOIN finance.contract_attachments a "
            f"ON a.contract_id = c.id AND a.removed_at IS NULL WHERE c.id = '{self.engano}' GROUP BY c.id")
        self.confere(REMOVIDO[1], [] if veio == (404, False, [[MOTIVO, "1"]]) else [
            f"(página, na lista, motivo e vias no banco): {veio}"], "404; o motivo e uma via no banco")

    def ida_removido(self):
        erros = self.confere_removido()
        versao = self.contratos("&status=removed")[self.engano]["version"]
        self.pede_ok(self.f, "POST", f"/contracts/{self.engano}/restore", {"version": versao})
        c = self.contratos().get(self.engano, {})
        veio = c.get("signed"), c.get("removal_reason"), self.engano in self.contratos("&status=removed")
        if veio != (True, None, False):
            erros.append(f"depois de voltar, (via assinada, motivo, em \"Removidos\"): {veio}")
        self.confere(REMOVIDO[2], erros, "de volta na lista, com a via assinada")

    # ---------- saida relancada em outra safra ----------

    def relanca_em(self, ticket, safra, **motivo):
        return self.pede(self.f, "POST", f"/tickets/{ticket}/repost", {"harvest_id": safra, **motivo})

    def troca_de_safra(self, ticket, safra, **motivo):
        """Aprovado antes, o ticket digitado espera de novo: a safra mudou."""
        codigo, corpo = self.relanca_em(ticket, safra, **motivo)
        if codigo != 200:
            raise Parada(f"relançar em outra safra respondeu {codigo}: {str(corpo)[:300]}")
        self.aprova_se_espera(ticket)
        self.espera_estoque(ticket, "posted")

    def motivos_da_troca(self):
        return self.sql("SELECT after->>'reason' FROM audit.change_records WHERE action = 'weighing.ticket.repost' "
                        f"AND entity_id = '{self.trocada}' AND after->>'reason' IS NOT NULL")

    def confere_outra_safra(self, gramas):
        linhas = self.api("GET", f"/stock-balances?harvest_id={self.safra_de_antes}&company_stock=true", empresa=self.f)
        veio = [linha["quantity"] for linha in linhas], self.motivos_da_troca()
        return [] if veio == ([gramas], [[MOTIVO]]) else [
            f"(gramas na outra safra, motivos): {veio}, e não {gramas} g"]

    def nova_outra_safra(self):
        """Sem o motivo pede tambem a aba aberta antes da troca de versao, e uma chave de integracao."""
        self.trocada = self.saida_de_sorgo("STU1V23", 18_000, partners={"customer": self.cliente})[0]
        self.pede_desfazer(self.trocada, "feito")
        erros = self.recusado("sem motivo", f"Informe o {TROCA}.",
                              lambda: self.relanca_em(self.trocada, self.safra_de_antes))
        self.troca_de_safra(self.trocada, self.safra_de_antes, reason=MOTIVO)
        self.espera(120, "o motivo no histórico", self.motivos_da_troca)
        self.confere(OUTRA_SAFRA[0], erros + self.confere_outra_safra(17 * T),
                     "422 sem motivo; 3 t saíram da outra safra")

    def volta_outra_safra(self):
        erros = self.confere_outra_safra(17 * T)
        self.trocada_la = self.saida_de_sorgo("STU2V23", 19_000, partners={"customer": self.cliente})[0]
        self.pede_desfazer(self.trocada_la, "feito")
        erros += self.recusado("com motivo", "bad_request",
                               lambda: self.relanca_em(self.trocada_la, self.safra_de_antes, reason=MOTIVO))
        self.troca_de_safra(self.trocada_la, self.safra_de_antes)
        self.confere(OUTRA_SAFRA[1], erros + self.confere_outra_safra(13 * T),
                     "mais 4 t saíram da outra safra, sem motivo; com ele, que lá não existe, 400")

    def ida_outra_safra(self):
        erros = self.confere_outra_safra(13 * T)
        self.pede_desfazer(self.trocada_la, "feito")
        erros += self.recusado("sem motivo", f"Informe o {TROCA}.",
                               lambda: self.relanca_em(self.trocada_la, self.safras["sorghum"]))
        self.troca_de_safra(self.trocada_la, self.safras["sorghum"], reason=MOTIVO)
        self.confere(OUTRA_SAFRA[2], erros + self.confere_outra_safra(17 * T),
                     "422 sem motivo; as 4 t voltaram para ela")

    # ---------- chave de integracao com permissao so da nova ----------

    def confere_chave(self, *certas):
        veio = sorted(self.api("GET", f"/integration-keys/{self.chave}", empresa=self.f)["permissions"])
        return [] if veio == sorted(certas) else [f"permissões da chave: {veio}, e não {sorted(certas)}"]

    def nova_chave(self):
        self.chave = self.api("POST", "/integration-keys", {
            "name": "Chave inventada", "permissions": ["partner:read", SEM_SALARIO]}, empresa=self.f)["id"]
        self.confere(CHAVE[0], self.confere_chave("partner:read", SEM_SALARIO), f"partner:read e {SEM_SALARIO}")

    def volta_chave(self):
        erros = self.confere_chave("partner:read", SEM_SALARIO)
        self.pede_ok(self.f, "PATCH", f"/integration-keys/{self.chave}", {
            "permissions": ["partner:read", "partner:create", SEM_SALARIO]})  # a tela manda de volta as que ja tem
        self.confere(CHAVE[1], erros + self.confere_chave("partner:read", "partner:create", SEM_SALARIO),
                     "200, com as três")

    def ida_chave(self):
        self.confere(CHAVE[2], self.confere_chave("partner:read", "partner:create", SEM_SALARIO), "as três")

    # ---------- estoque da companhia abaixo de zero ----------

    def confere_casa(self, certo):
        """O saldo da companhia em cevada, na lista do produto e na dos negativos."""
        cevada = self.produtos["barley"]
        do_produto = self.api("GET", f"/stock-balances?product_id={cevada}&company_stock=true", empresa=self.f)
        negativos = self.api("GET", "/stock-balances?negative=true&per_page=100", empresa=self.f)
        veio = [linha["quantity"] for linha in do_produto], [
            linha["quantity"] for linha in negativos if linha["product_id"] == cevada and linha["owner_id"] is None]
        return [] if veio == ([certo], [certo]) else [f"cevada da companhia: {veio}, e não {certo} g nas duas listas"]

    def relanca(self, carga):
        """Como "Relançar", e como "Relançar várias", que a tela faz uma por uma."""
        self.pede_ok(self.f, "POST", f"/tickets/{carga}/repost", {})
        self.espera_estoque(carga, "posted")

    def saida_de_cevada(self, **mais):
        return self.pede(self.f, "POST", "/movements", {
            "kind": "exit", "counterparty_id": self.cliente,
            "lines": [{"product_id": self.produtos["barley"], "quantity": T}], **mais})

    def nova_negativo(self):
        lista = {linha["ticket"]["id"]: linha["can_repost"] for linha in self.api(
            "GET", "/tickets/refused?per_page=100", empresa=self.f)}
        veio = [lista.get(carga) for carga in self.presas]
        erros = [] if veio == [True, True] else [f"em Cargas recusadas, com \"Relançar\": {veio}"]
        for carga in self.presas:
            self.relanca(carga)
        self.confere(GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][0], erros + self.confere_casa(-16 * T),
                     f"duas relançadas; saldo {-16 * T} g, também em \"só negativos\"")

    def volta_negativo(self):
        erros = self.confere_casa(-16 * T)
        self.movimento("adjustment", 3 * T, produto=self.produtos["barley"], direction="increase",
                       reason="Contagem inventada de cevada")
        erros += self.recusado("saída", "insufficient_stock",
                               lambda: self.saida_de_cevada(confirm_negative_balance=True))
        self.presa_na_volta = self.balanca_manda("barley", "outbound", 17_000)
        self.espera_estoque(self.presa_na_volta, "rejected")
        self.confere(GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][1], erros + self.confere_casa(-13 * T),
                     f"{-16 * T} g; com 3 t de entrada, {-13 * T} g; saída e carga com insufficient_stock")

    def ida_negativo(self):
        erros = self.confere_casa(-13 * T)
        self.relanca(self.presa_na_volta)
        erros += self.confere_casa(-15 * T)
        erros += self.recusado("saída sem confirmar", "negative_balance_unconfirmed", self.saida_de_cevada)
        codigo = self.saida_de_cevada(confirm_negative_balance=True)[0]
        if codigo not in (200, 201):
            erros.append(f"a saída confirmada respondeu {codigo}")
        self.confere(GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][2], erros + self.confere_casa(-16 * T),
                     f"{-13 * T} g; carga da volta lançada; 422 sem confirmar; confirmada, {-16 * T} g")

    # ---------- aprovacao do ticket digitado ----------

    def aprovacao(self, ticket):
        return (self.ticket(ticket).get("manual") or {}).get("approval") or {}

    def decide(self, ticket, como, **mais):
        self.pede_ok(self.f, "POST", f"/manual-tickets/{ticket}/{como}",
                     {"version": self.aprovacao(ticket)["version"], **mais})

    def confere_fora(self):
        """O que espera e o recusado: fora do estoque, cada um com o seu motivo, e sem "Relançar"."""
        erros = []
        for ticket, motivo, codigo in ((self.esperando, "awaiting_approval", "manual_ticket_awaiting_approval"),
                                       (self.negado, "approval_refused", "manual_ticket_refused")):
            t = self.ticket(ticket)
            if (t["stock_status"], t["stock_rejection"]) != ("rejected", motivo):
                erros.append(f"{motivo}: está {t['stock_status']} {t['stock_rejection']}")
            erros += self.recusado(f"\"Relançar\" ({motivo})", codigo,
                                   lambda: self.pede(self.f, "POST", f"/tickets/{ticket}/repost", {}))
        return erros

    def nova_aprovacao(self):
        saldo, sorgo = self.saldo("sorghum"), self.produtos["sorghum"]
        aprovado, self.esperando, self.negado = (
            self.manual(f"MNO{n}P34", 24_000 + 1_000 * n, aprova=n == 1, product_id=sorgo) for n in (1, 2, 3))
        self.espera_estoque(aprovado, "posted")
        self.decide(self.negado, "refuse", reason=MOTIVO)
        erros = self.confere_fora()
        for filtro, certo in (("waiting", self.esperando), ("refused", self.negado)):
            veio = [t["id"] for t in self.api("GET", f"/tickets?manual_approval={filtro}&per_page=100", empresa=self.f)]
            if veio != [certo]:
                erros.append(f"{len(veio)} ticket(s) no filtro {filtro}, e não só o do ensaio")
        if self.saldo("sorghum") != saldo + 10 * T:
            erros.append(f"saldo {saldo} -> {self.saldo('sorghum')}")
        self.confere(GRUPOS["MANUAL_APPROVAL_ACTIVE"][1][0], erros, "só as 10 t do aprovado entraram")

    def volta_aprovacao(self):
        saldo = self.saldo("sorghum")
        codigo = self.pede(self.f, "PATCH", f"/tickets/{self.esperando}",
                           {"gross_weight_kg": 26_600, "reason": MOTIVO})[0]
        erros = [] if codigo == 200 else [f"corrigir o peso respondeu {codigo}"]
        erros += self.confere_fora()
        lista = {t["id"] for t in self.api("GET", "/tickets?stock_status=rejected&per_page=100", empresa=self.f)}
        if not {self.esperando, self.negado} <= lista:
            erros.append("fora da lista de recusados pelo estoque")
        if self.saldo("sorghum") != saldo:
            erros.append(f"o saldo mudou: {saldo} -> {self.saldo('sorghum')}")
        self.confere(GRUPOS["MANUAL_APPROVAL_ACTIVE"][1][1], erros, "422 com o motivo de cada um; saldo igual")

    def ida_aprovacao(self):
        saldo, erros = self.saldo("sorghum"), self.confere_fora()
        self.decide(self.esperando, "approve")
        self.espera_estoque(self.esperando, "posted")
        vezes = self.um_efeito(f"inventory.movements WHERE origin = 'ticket' AND origin_id = '{self.esperando}'")
        entrou = self.saldo("sorghum") - saldo
        if (vezes, entrou) != (1, 11_600_000):
            erros.append(f"entrou {vezes} vez(es), {entrou} g, e não 11.600.000 g uma vez")
        self.confere(GRUPOS["MANUAL_APPROVAL_ACTIVE"][1][2], erros, "11.600 kg, o peso corrigido na volta")

    # ---------- fixacao usada, em contrato com corretor por percentual ----------

    def venda_de_sorgo(self, **mais):
        return {"kind": "sale", "partner_id": self.cliente, "product_id": self.produtos["sorghum"],
                "harvest_id": self.safras["sorghum"], "delivery_from": self.hoje.isoformat(),
                "delivery_until": (self.hoje + dt.timedelta(days=30)).isoformat(), **mais}

    def fixa(self, preco):
        self.fixacao = self.api("POST", "/fixations", {
            "contract_id": self.a_fixar, "quantity": A_FIXAR, "price_per_sack": preco,
            "fixed_on": self.hoje.isoformat()}, empresa=self.f)["id"]

    def exclui_fixacao(self):
        self.pede_ok(self.f, "DELETE", f"/fixations/{self.fixacao}", {"reason": MOTIVO})

    def confere_fixacao(self, preco, *estornadas):
        """O valor da carga, a comissao que vale e as estornadas; sem preco, a carga e a comissao esperam."""
        carga = self.api("GET", f"/sales/{self.carga_a_fixar}", empresa=self.f)["value"]
        comissoes = self.api("GET", f"/commissions?contract_id={self.a_fixar}&per_page=100", empresa=self.f)
        veio = carga, sorted((c["status"], c["value"] or 0) for c in comissoes)
        vale = ("earned", preco * SACAS // 100) if preco else ("pending", 0)
        certo = preco and preco * SACAS, sorted([vale, *(("reversed", p * SACAS // 100) for p in estornadas)])
        return [] if veio == certo else [f"(valor da carga, comissões): {veio}, e não {certo}"]

    def nova_fixacao(self):
        contrato = self.venda_de_sorgo(
            quantity=30 * T, pricing="to_be_fixed", payment_modality="on_fixation", payment_term_days=0)
        contrato["brokerage"] = {"broker_id": self.pessoa_nova("Corretor Exemplo Percentual", "broker", self.f),
                                 "rate": {"kind": "percentage", "value": "1.00"}, "due_on": contrato["delivery_until"]}
        self.a_fixar = self.api("POST", "/contracts", contrato, empresa=self.f)["id"]
        self.carga_a_fixar = self.carga_do_contrato("MNO6P34", 33_000, self.a_fixar)
        erros = self.confere_fixacao(None)
        self.fixa(10_000)
        erros += self.confere_fixacao(10_000)
        self.exclui_fixacao()
        erros += self.confere_fixacao(None, 10_000)
        self.fixa(11_000)
        self.confere(FIXACAO[0], erros + self.confere_fixacao(11_000, 10_000),
                     "300 sacas: R$ 100,00, esperando, R$ 110,00; comissão de R$ 300,00 estornada, vale R$ 330,00")

    def volta_fixacao(self):
        erros = self.confere_fixacao(11_000, 10_000)
        self.exclui_fixacao()
        erros += self.confere_fixacao(None, 10_000, 11_000)
        self.fixa(12_000)
        self.confere(FIXACAO[1], erros + self.confere_fixacao(12_000, 10_000, 11_000),
                     "mesmos números; excluída e fixada a R$ 120,00: vale R$ 360,00, com duas estornadas")

    def ida_fixacao(self):
        erros = self.confere_fixacao(12_000, 10_000, 11_000)
        motivos = self.sql("SELECT r.reason_code, r.amount FROM finance.commission_reversals r "
                           "JOIN finance.commissions c ON c.id = r.commission_id "
                           "JOIN finance.brokerages b ON b.id = c.brokerage_id "
                           f"WHERE b.contract_id = '{self.a_fixar}' ORDER BY r.amount")
        if motivos != [["fixation_released", "30000"], ["fixation_released", "33000"]]:
            erros.append(f"motivos dos estornos: {motivos}")
        self.confere(FIXACAO[2], erros, "R$ 360,00; as duas com fixation_released, R$ 300,00 e R$ 330,00")

    # ---------- contrato por valor ----------

    def saida_de_sorgo(self, placa, bruto, **mais):
        """O ticket de saida e a venda que ele abre."""
        ticket = self.manual(placa, bruto, direction="outbound", product_id=self.produtos["sorghum"],
                             harvest_id=self.safras["sorghum"], **mais)
        self.espera_estoque(ticket, "posted")
        return ticket, self.espera(120, "a venda da carga", lambda: self.api(
            "GET", f"/sales?ticket_id={ticket}", empresa=self.f))[0]["id"]

    def carga_do_contrato(self, placa, bruto, contrato):
        _, venda = self.saida_de_sorgo(placa, bruto, partners={"customer": self.cliente})
        self.pede_ok(self.f, "PATCH", f"/sales/{venda}", {"contract_id": contrato})
        return venda

    def confere_valor(self, entregue, valor=VALOR):
        c = self.api("GET", f"/contracts/{self.contrato_valor}", empresa=self.f)
        veio = c["quantity"], c["agreed_value"], c["delivered_value"], c["missing_value"]
        certo = None, valor, entregue, valor - entregue
        return [] if veio == certo else [f"(sacas, valor, entregue, falta): {veio}, e não {certo}"]

    def nova_valor(self):
        self.por_valor = self.venda_de_sorgo(
            pricing="fixed", price_per_sack=SACA_FIXA, payment_modality="on_delivery", agreed_value=VALOR)
        self.contrato_valor = self.api("POST", "/contracts", self.por_valor, empresa=self.f)["id"]
        self.carga_do_contrato("MNO4P34", 27_000, self.contrato_valor)
        self.confere(GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][0], self.confere_valor(200 * SACA_FIXA),
                     "12 t: 200 sacas, R$ 26.000,00 de R$ 50.000,00")

    def volta_valor(self):
        erros, caminho = self.confere_valor(200 * SACA_FIXA), f"/contracts/{self.contrato_valor}"
        erros += self.recusado("cadastro", "contract_by_value_unavailable",
                               lambda: self.pede(self.f, "POST", "/contracts", self.por_valor))
        erros += self.recusado("alteração", "contract_by_value_unavailable",
                               lambda: self.pede(self.f, "PATCH", caminho, {"notes": "Observação inventada"}))
        self.carga_do_contrato("MNO5P34", 21_000, self.contrato_valor)
        self.confere(GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][1], erros + self.confere_valor(300 * SACA_FIXA),
                     "mesmos números; com mais 6 t, R$ 39.000,00; cadastro e alteração recusados")

    def ida_valor(self):
        erros, novo = self.confere_valor(300 * SACA_FIXA), VALOR + 100_000
        self.pede_ok(self.f, "PATCH", f"/contracts/{self.contrato_valor}", {"agreed_value": novo})
        self.confere(GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][2], erros + self.confere_valor(300 * SACA_FIXA, novo),
                     "R$ 39.000,00 entregues; valor alterado para R$ 51.000,00")

    # ---------- "Quantidade ou valor" no formulario ----------

    def imprime(self):
        veio = self.pede_ok(self.f, "POST", f"/printable-forms/templates/{self.formulario}/issue-preview", {
            "template_version": 1, "record_id": self.contrato_valor, "free_values": {}})["data"]
        certo = veio["page_count"] == 1 and not (veio["missing"] or veio["invalid"] or veio["too_long"])
        return [] if certo else [f"páginas {veio['page_count']}, falta {veio['missing']}, inválido {veio['invalid']}"]

    def nova_formulario(self):
        f, caminho = self.f, "/printable-forms/templates"
        self.formulario = self.api("POST", caminho, {"kind": "document", "name": "Contrato por valor inventado"},
                                   empresa=f)["id"]
        caminho += f"/{self.formulario}"

        def versao():
            return self.api("GET", caminho, empresa=f)["draft"]["row_version"]

        self.pede_ok(f, "PUT", caminho + "/draft", {"definition": FORMULARIO, "row_version": versao()})
        self.pede_ok(f, "POST", caminho + "/publish", {"row_version": versao()})
        self.confere(GRUPOS["QUANTITY_OR_VALUE_OPEN"][1][0], self.imprime(), "uma página, sem nada faltando")

    def volta_formulario(self):
        self.confere(GRUPOS["QUANTITY_OR_VALUE_OPEN"][1][1], self.imprime(), "uma página, sem nada faltando")

    # ---------- motivo ao desfazer um lancamento ----------

    def caixa(self):
        return self.conta_de(self.f, "Caixa inventado")

    def extrato(self, mais=""):
        return {t["id"]: t for t in self.api(
            "GET", f"/transactions?account_id={self.caixa()}&per_page=100{mais}", empresa=self.f)}

    def nova_motivo(self):
        tarifa = self.api("POST", "/categories", {"name": "Tarifa inventada", "kind": "expense"}, empresa=self.f)["id"]
        self.com_motivo, self.sem_motivo = (self.api("POST", "/transactions", {
            "account_id": self.caixa(), "category_id": tarifa, "direction": "out", "amount": 10_000 * n,
            "occurred_on": self.hoje.isoformat(), "description": f"Tarifa inventada {n}"}, empresa=self.f)["id"]
            for n in (1, 2))
        caminho = f"/transactions/{self.com_motivo}"
        erros = self.recusado("desfazer sem motivo", '"field": "reason"',
                              lambda: self.pede(self.f, "DELETE", caminho, {}))
        self.pede_ok(self.f, "DELETE", caminho, {"reason": MOTIVO})
        if self.extrato("&include_reversed=true")[self.com_motivo].get("reversal_reason") != MOTIVO:
            erros.append("o motivo não ficou com o lançamento")
        self.confere(GRUPOS["REVERSAL_REASON_REQUIRED"][1][0], erros, "422 em reason; com motivo, desfeito e guardado")

    def volta_motivo(self):
        extrato = self.extrato()
        vivos = self.sem_motivo in extrato, self.com_motivo in extrato
        erros = [] if vivos == (True, False) else [f"no extrato (o vivo, o desfeito): {vivos}"]
        codigo = self.pede(self.f, "DELETE", f"/transactions/{self.sem_motivo}")[0]
        if codigo != 200 or self.sem_motivo in self.extrato():
            erros.append(f"desfazer sem motivo respondeu {codigo}")
        self.confere(GRUPOS["REVERSAL_REASON_REQUIRED"][1][1], erros, "o desfeito não aparece; desfazer responde 200")

    def ida_motivo(self):
        extrato = self.extrato("&include_reversed=true")
        veio = [extrato[i].get("reversal_reason") for i in (self.com_motivo, self.sem_motivo)]
        self.confere(GRUPOS["REVERSAL_REASON_REQUIRED"][1][2],
                     [] if veio == [MOTIVO, None] else [f"tem motivo: {[v is not None for v in veio]}"],
                     "o motivo da nova; o da volta vazio")

    # ---------- credito do cliente ----------

    def creditos(self, campo):
        """{credito: valor}. Na nova, `balance` e o que resta; na volta, `amount` ja e o que resta."""
        return {c["id"]: c[campo] for c in self.api(
            "GET", f"/titles/{self.com_credito}", empresa=self.f).get("customer_credits", [])}

    def confere_restam(self, campo):
        veio, certo = self.creditos(campo), self.restam
        return [] if veio == certo else [f"restam {sorted(veio.values())}, e não {sorted(certo.values())}"]

    def capacidade(self):
        """Quanto ainda posso receber, em centavos."""
        return self.api("GET", CAPACIDADE, empresa=self.f)["capacity"]

    def confere_capacidade(self, certa):
        veio = self.capacidade()
        return [] if veio == certa else [f"quanto ainda posso receber: {veio} centavos, e não {certa}"]

    def versao_da_conta(self, conta):
        return self.api("GET", f"/titles/{conta}", empresa=self.f)["version"]

    def comprovante(self, baixa, valor):
        """O da devolucao, por SQL: no ensaio o endereco dos arquivos nao existe, e o envio nao funciona."""
        documento, f, quem = uuid.uuid4(), self.f, self.pessoa
        self.sql(
            "BEGIN; INSERT INTO finance.documents (id, company_id, doc_type, created_by, created_at, updated_at, "
            f"refund) VALUES ('{documento}', '{f}', 'comprovante', '{quem}', now(), now(), true); "
            "INSERT INTO finance.document_versions (id, company_id, document_id, number, media, content_type, "
            f"size_bytes, sha256, uploaded_by, uploaded_at) VALUES ('{uuid.uuid4()}', '{f}', '{documento}', 1, 'pdf', "
            f"'application/pdf', 1, '{'0' * 64}', '{quem}', now()); "
            "INSERT INTO finance.document_payment_proofs (document_id, company_id, doc_type, source, amount) "
            f"VALUES ('{documento}', '{f}', 'comprovante', 'manual', {valor}); "
            "INSERT INTO finance.document_links (id, company_id, document_id, doc_type, target, settlement_id, "
            f"linked_by, linked_at) VALUES ('{uuid.uuid4()}', '{f}', '{documento}', 'comprovante', 'settlement', "
            f"'{baixa}', '{quem}', now()); COMMIT;")
        return str(documento)

    def nova_credito(self):
        f, hoje, caixa = self.f, self.hoje.isoformat(), self.caixa()
        saida = self.movimento("exit", 3 * T, counterparty_id=self.cliente)
        venda = self.espera(120, "a venda do crédito", lambda: self.api(
            "GET", f"/sales?movement_id={saida}", empresa=f))[0]["id"]
        self.pede_ok(f, "PATCH", f"/sales/{venda}", {"price_per_sack": 12_000})
        self.vendida = self.api("GET", f"/sales/{venda}", empresa=f)["title_id"]
        receita = next(c["id"] for c in self.api("GET", "/categories?kind=income&per_page=100", empresa=f)
                       if c["name"] == "Receita inventada")
        self.com_credito = self.api("POST", "/titles", {
            "kind": "receivable", "partner_id": self.cliente, "category_id": receita, "confirm_duplicate": True,
            "description": "Conta paga com crédito", "installments": [{"amount": 80_000, "due_on": hoje}]},
            empresa=f)["id"]
        for falta in self.api("GET", CAPACIDADE, empresa=f)["missing_board_prices"]:  # sem lousa ele nao da o valor
            self.api("POST", "/board-prices", {"product_id": falta["product_id"], "price_per_sack": 10_000}, empresa=f)
        self.foto_quieta()  # nada em curso: dai em diante, so este passo muda quanto ainda posso receber
        podia, baixas = self.capacidade(), []
        for valor in (100_000, 60_000):
            baixas.append(self.api("POST", "/settlements", {
                "title_id": self.vendida, "version": self.versao_da_conta(self.vendida), "installment_number": 1,
                "account_id": caixa, "amount": valor, "settled_on": hoje}, empresa=f)["id"])
            self.pede_ok(f, "DELETE", f"/settlements/{baixas[-1]}",
                         {"reason": MOTIVO, "to_correct": False, "keep_as_credit": True})
        inteiros = self.creditos("balance")
        erros = [] if sorted(inteiros.values()) == [60_000, 100_000] else [f"créditos: {sorted(inteiros.values())}"]
        erros += self.confere_capacidade(podia)  # o dinheiro entrou, e e do cliente
        usado, devolvido = sorted(inteiros, key=inteiros.get, reverse=True)
        self.movidos = []
        for credito, como, corpo in (
                (usado, "use", {"title_id": self.com_credito, "version": self.versao_da_conta(self.com_credito),
                                "amount": 50_000}),
                (devolvido, "return", {"account_id": caixa, "amount": 25_000, "returned_on": hoje,
                                       "refund_document_id": self.comprovante(baixas[1], 25_000)})):
            feito = self.pede_ok(f, "POST", f"/partner-credits/{credito}/{como}", corpo)["data"]
            self.movidos.append((credito, feito["id"]))
        self.restam = {usado: 50_000, devolvido: 35_000}
        self.usos = [s["id"] for s in self.api("GET", f"/titles/{self.com_credito}", empresa=f)["settlements"]
                     if s["offset_purpose"] == "credit_use"]
        self.devolucoes = [i for i, t in self.extrato().items() if t["origin"] == "credit_return"]
        erros += self.confere_restam("balance") + self.confere_capacidade(podia + 50_000)
        if (len(self.usos), len(self.devolucoes)) != (1, 1):
            erros.append(f"{len(self.usos)} uso(s) na conta e {len(self.devolucoes)} devolução(ões) no extrato")
        self.confere(GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][0], erros,
                     "restam R$ 500,00 e R$ 350,00, fora de quanto ainda posso receber")

    def volta_credito(self):
        erros = self.confere_restam("amount")
        na_nova, aqui = (veio[CAPACIDADE]["data"]["capacity"] for veio in (self.paginas, self.paginas_na_volta))
        if na_nova != aqui:
            erros.append(f"quanto ainda posso receber: {na_nova} centavos na nova, {aqui} ao chegar na volta")
        erros += self.recusado("desfazer o uso", "settlement_of_customer_credit", lambda: self.pede(
            self.f, "DELETE", f"/settlements/{self.usos[0]}", {"reason": MOTIVO, "to_correct": False}))
        erros += self.recusado("desfazer a devolução", "transaction_of_customer_credit", lambda: self.pede(
            self.f, "DELETE", f"/transactions/{self.devolucoes[0]}"))
        self.confere(GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][1], erros,
                     "R$ 500,00 e R$ 350,00; quanto ainda posso receber igual ao da nova; as duas com 422")

    def ida_credito(self):
        erros, podia = self.confere_restam("balance"), self.capacidade()
        for credito, movido in self.movidos:
            self.pede_ok(self.f, "DELETE", f"/partner-credits/{credito}/moves/{movido}", {"reason": MOTIVO})
        inteiros = sorted(self.creditos("balance").values())
        if inteiros != [60_000, 100_000]:
            erros.append(f"depois de desfazer: {inteiros}")
        erros += self.confere_capacidade(podia - 50_000)
        self.confere(GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][2], erros,
                     "de volta a R$ 1.000,00 e R$ 600,00; quanto ainda posso receber cai R$ 500,00")

    # ---------- paginas e listas ----------

    def onde_aparece(self):
        nomes = {nome for nome, _ in self.grupos}
        listas = ["/tickets", "/tickets?stock_status=rejected", "/stock-balances",
                  "/stock-balances?negative=true&exclude_closed_harvests=true", "/movements", "/sales", "/contracts",
                  "/titles", "/settlements", "/fixations", "/commissions"]
        caminhos = [c + ("&" if "?" in c else "?") + "per_page=100" for c in listas]
        caminhos += ["/accounts", "/dashboard", CAPACIDADE]
        if nomes & {"motivo", "credito"}:
            caminhos.append(f"/transactions?account_id={self.caixa()}&per_page=100")
        if "sorghum" in self.safras:
            caminhos += [f"/finance/reports/{relatorio}?harvest_id={self.safras['sorghum']}"
                         for relatorio in ("harvest-position", "contracts-totals")]
        return caminhos + [f"/{rota}/{getattr(self, atributo)}" for rota, atributo in (
            ("contracts", "a_fixar"), ("sales", "carga_a_fixar"), ("tickets", "esperando"), ("tickets", "negado"),
            ("contracts", "contrato_valor"), ("printable-forms/templates", "formulario"), ("titles", "vendida"),
            ("titles", "com_credito"))
            if hasattr(self, atributo)]

    def guarda_paginas(self):
        self.foto_quieta()  # um evento em curso mudaria os numeros entre a nova e a volta
        self.paginas = {}
        for caminho in self.onde_aparece():
            codigo, self.paginas[caminho] = self.pede(self.f, "GET", caminho)
            if codigo != 200:
                raise Parada(f"{ID.sub('{id}', caminho)} respondeu {codigo} já na nova")

    def volta_paginas(self):
        erros, self.paginas_na_volta = [], {}
        for caminho, na_nova in self.paginas.items():
            codigo, corpo = self.pede(self.f, "GET", caminho)
            self.paginas_na_volta[caminho] = corpo
            rota = ID.sub("{id}", caminho)
            if codigo != 200:
                erros.append(f"{rota}: {codigo}")
            elif campos := sorted(set(self.diferencas(corpo, na_nova))):
                self.nota(f"na volta, {rota} difere da nova em: {'; '.join(campos[:12])}")
        self.confere(V_PAGINAS, erros, f"{len(self.paginas)} endereços responderam 200")


def mais_escritas():
    rotas, modelo = r7.rotas, "/printable-forms/templates"
    r7.ESCRITAS["antiga"] += rotas("post", "/company-links")
    r7.ESCRITAS["nova"] += (
        rotas("post", "/tickets/{id}/repost", "/manual-tickets/{id}/approve", "/manual-tickets/{id}/refuse",
              "/contracts", "/fixations", "/titles", "/settlements", "/transactions", "/partner-credits/{id}/use",
              "/partner-credits/{id}/return", modelo, modelo + "/{id}/publish", modelo + "/{id}/issue-preview",
              "/employee-payments", "/employee-payments/{id}/cancel", "/products", "/integration-keys",
              "/sales/{id}/cancel", "/auth/codes", "/auth/sessions", "/input-purchases", "/partners")
        + rotas("put", modelo + "/{id}/draft") + rotas("patch", "/contracts/{id}")
        + rotas("delete", "/fixations/{id}", "/transactions/{id}", "/settlements/{id}", "/contracts/{id}",
                "/partner-credits/{id}/moves/{move_id}"))
    r7.ESCRITAS["volta"] += (
        rotas("post", "/tickets", "/tickets/{id}/repost", "/manual-tickets", "/movements", "/contracts", "/fixations",
              modelo + "/{id}/issue-preview", "/employee-payments", "/sales/{id}/cancel", "/partners/{id}/purge",
              "/auth/codes", "/auth/sessions")
        + rotas("patch", "/contracts/{id}", "/sales/{id}", "/products/{id}", "/integration-keys/{id}")
        + rotas("delete", "/fixations/{id}", "/transactions/{id}", "/settlements/{id}", "/partners/{id}"))


def instala_chaves():
    """O ensaio 7 so le as chaves _ACTIVE, _OPEN e _OFFERED; estas sao lidas aqui, do servidor da nova."""
    de_antes = r7.interruptores

    def todas(linhas):
        no_servidor = r7.git("grep", "-hE", f"const ({'|'.join(GRUPOS)})", r1.NOVA, "--", "backend").stdout
        return de_antes(linhas) | ligadas(no_servidor)

    r7.interruptores = todas


def vezes(comando, *erros):
    """Quantas vezes roda um comando que falha com estes erros, nesta ordem, e quantas ele avisa."""
    class Mudo:
        avisos = 0

        def nota(self, texto):
            self.avisos += 1

    def roda(self, comando, **resto):
        nonlocal rodou
        rodou += 1
        if rodou <= len(erros):
            raise Parada(f"docker build saiu com 1: {erros[rodou - 1]}")

    rodou, mudo = 0, Mudo()
    try:
        insiste(roda)(mudo, comando)
    except Parada:
        return rodou, mudo.avisos, "parou"
    return rodou, mudo.avisos, "seguiu"


def autoteste_da_rede():
    monta, fora = ["docker", "build", "-t", "x"], "rust:1: unexpected status from HEAD request to x: 502 Bad Gateway"
    rust = "503 |     soma(a);\nerror: could not compile `finance` (lib) due to 1 previous error"
    r1.PARAR.set()  # para nao esperar os 60 s
    assert vezes(monta) == (1, 0, "seguiu")
    assert vezes(monta, fora, "net/http: TLS handshake timeout") == (3, 2, "seguiu")
    assert vezes(monta, *[fora] * 3) == (3, 2, "parou")
    assert vezes(["docker", "compose", "-p", "x", "up", "-d"], "429 Too Many Requests") == (2, 1, "seguiu")
    for erro in (rust, "#12 502.3 No space left on device", "src/a.rs:504:9: outro erro"):
        assert vezes(monta, erro) == (1, 0, "parou"), erro
    assert vezes(["docker", "exec", "x", "psql"], "connection reset by peer") == (1, 0, "parou")
    r1.PARAR.clear()


def autoteste():
    r8.autoteste()
    autoteste_da_rede()
    por_linha = [grupo for _, _, grupos in POR_LINHA for grupo in grupos.items()]
    grupos = [("fixacao", FIXACAO), *(g[:2] for g in POR_TEXTO), *por_linha, *GRUPOS.values()]
    nomes = [item for _, itens in grupos for item in itens] + [V_PAGINAS]
    assert len(set(nomes)) == len(nomes) == 54
    assert not set(nomes) & {*r7.ESPERAS, *r7.NOVOS, *r8.ITENS}
    for nome, itens in grupos:
        for fase, _ in zip(FASES, itens):
            assert callable(getattr(Estado, f"{fase}_{nome}", None)), (fase, nome)
    lidas = ligadas("pub const COMPANY_NEGATIVE_ACTIVE: bool = true;\nconst QUANTITY_OR_VALUE_OPEN: bool = false;\n"
                    "pub const CUSTOMER_CREDIT_ACTIVE : bool = false;\n")
    assert [c for c in GRUPOS if lidas[c] == "desligado"] == ["QUANTITY_OR_VALUE_OPEN", "CUSTOMER_CREDIT_ACTIVE"]
    assert ID.sub("{id}", f"/titles/{uuid.uuid4()}?x=1") == "/titles/{id}?x=1"
    mais_escritas()
    assert ("post", "/tickets/{id}/repost") in r7.ESCRITAS["volta"]
    print("autoteste 9: certo")


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        autoteste()
        sys.exit(0)
    r8.mais_escritas()
    mais_escritas()
    instala_chaves()
    r1.Comum.roda = insiste(r1.Comum.roda)
    r7.Estado = Estado
    sys.exit(r7.principal())
