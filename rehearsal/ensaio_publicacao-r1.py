#!/usr/bin/env python3
"""Ensaio da publicacao 0198102c -> ba787c33 (primeira leva), ida, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r1.py --pasta PASTA_NOVA
Reusa as pecas do ensaio_publicacao.py. Ver LEIA-r1.md.
"""
import argparse
import atexit
import hashlib
import http.client
import json
import os
import re
import signal
import socket
import sys
import threading
import time
import uuid
import datetime as dt
import urllib.parse
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import ensaio_publicacao as base  # noqa: E402

Parada, agora = base.Parada, base.agora
ANTIGA = "0198102c1d61193ff5c8ef08ee2ec75704d167cd"
NOVA = "ba787c330e879730fd326d799bb97273f75c1833"
# A arvore de a60ebb0d (codigo da antiga, migrations da nova): o script a monta e confere com esta.
VOLTA = "91ac02a81de6a69ebd019200b990e68db80549aa"
QUANTAS = 10
INDICES = ("titles_origin_active_key", "titles_origin_seq_key", "commissions_origin_active_key")
RETIRADO = "titles_origin_key"
TOCADAS = (
    "finance.titles", "finance.sales", "finance.commissions", "finance.offsets", "finance.settlements",
    "finance.sale_allocations",
)
# Coluna nova NOT NULL com valor padrao: este, e so este, pode aparecer nas linhas antigas.
PADROES = {("finance.titles", "origin_seq"): 1}
# Rotas cujo conteudo pode mudar entre a nova e a volta (LEIA-r1.md diz por que).
PODEM_MUDAR = {
    "/movements", "/stock-balances", "/change-records", "/finance/reports/harvest-position", "/grain-debts/summary",
    "/harvest-closings/preview", "/assistant-connections", "/printable-forms/document-catalog",
}
RECUSA = "missing in the resolved migrations"
FORA = ("/auth", "/oauth", "/.well-known", "/health", "/uploads", "/assistant/confirmations")
PARAR = threading.Event()
# Gravacoes e recusas de que o ensaio depende: conferidas no texto das versoes antes de montar.
ESCRITAS = {
    "antiga": [("post", rota) for rota in (
        "/partners", "/contracts", "/fixations", "/board-prices", "/purchases", "/categories", "/titles",
        "/titles/{id}/not-charged/preview", "/titles/{id}/not-charged", "/manual-tickets", "/accounts",
        "/sharing-links", "/sharing-links/{id}/offers", "/intercompany-payments", "/companies")]
              + [("patch", "/sales/{id}")],
    "nova": [("patch", "/sales/{id}")],
}
LEITURAS = {
    "/contracts", "/sales", "/titles", "/tickets", "/purchases", "/fixations", "/company-exports",
    "/finance/reports/contracts-totals", "/finance/reports/harvest-position", "/finance/reports/receiving-capacity",
    "/finance/reports/categories", "/finance/reports/expenses",
}


class Comum(base.Ensaio):
    def roda(self, comando, **resto):
        if PARAR.is_set() and not self.limpo:
            raise Parada("parado porque outra parte falhou ou o ensaio foi interrompido")
        return super().roda(comando, **resto)


class Montagem(Comum):
    """As versoes e as imagens, uma vez so, para o ensaio."""

    def __init__(self, opcoes):
        super().__init__(opcoes)
        self.estados = []

    def confere_fontes(self):
        """Tudo que so depende do git e do texto, antes de montar."""
        super().confere_fontes()
        self.limpa_marcas()
        for versao, rotas in ESCRITAS.items():
            caminhos = json.loads(self.git("show", f"{self.versoes[versao]}:backend/openapi.json"))["paths"]
            faltam = [f"{metodo} {rota}" for metodo, rota in rotas if metodo not in caminhos.get(rota, {})]
            if versao == "antiga":
                faltam += [f"get {rota}" for rota in sorted(LEITURAS) if "get" not in caminhos.get(rota, {})]
            if faltam:
                raise Parada(f"a {versao} não tem as rotas de que o ensaio depende: {', '.join(faltam)}")
        migrations = b"\n".join(self.blobs[b][0] for b, _ in self.migs[self.versoes["nova"]].values()).decode()
        faltam = [t for t in ("finance.titles", "finance.commissions", "finance.offsets", RETIRADO, *INDICES)
                  if t not in migrations]
        if faltam:
            raise Parada(f"as migrations não falam de: {', '.join(faltam)}")

    def limpa_marcas(self):
        """Marca e texto que a outra versao nao tem em arquivo nenhum, e nao so nos .rs ou .ts.

        A volta leva as migrations da nova: os textos dos .sql entram no programa dela tambem.
        """
        resto = {}
        for arvore in self.arvores:
            for pasta, lidos in (("backend", (".rs",)), ("frontend", (".ts", ".tsx"))):
                resto[pasta, arvore] = b"\n".join(
                    a.read_bytes() for a in sorted((self.fonte(arvore) / pasta).rglob("*"))
                    if a.is_file() and a.suffix not in lidos)
        for (servico, esta, outra), textos in self.proprios.items():
            la = resto["frontend" if servico == "web" else "backend", outra]
            ficam = [t for t in textos if t.encode() not in la]
            if len(ficam) == len(textos):
                continue
            fora = [t for t in textos if t.encode() in la]
            self.nota(f"{servico} {esta[:7]}/{outra[:7]}: {len(fora)} de {len(textos)} textos não marcam a versão, "
                      f"porque a outra os tem fora do código: {', '.join(fora[:5])}")
            if len(ficam) < min(5, len(textos)):
                raise Parada(f"{servico} {esta[:7]}/{outra[:7]}: sobraram só {len(ficam)} textos para marcar a versão")
            self.proprios[servico, esta, outra] = ficam

    def confere_imagens(self):
        try:
            super().confere_imagens()
        except Parada as erro:
            raise Parada(f"{erro}{self.textos_errados()}")

    def textos_errados(self):
        """Quais textos estao na imagem errada, ou faltam na propria, e em qual imagem."""
        def conteudo(servico, arvore):
            tirado = self.pasta / "conteudo" / f"{servico}-{arvore[:12]}"
            if tirado.is_file():
                return tirado.read_bytes()
            pecas = [a.read_bytes() for a in tirado.rglob("*") if a.is_file() and a.suffix in (".js", ".css")]
            return b"\0".join(pecas) if pecas else None

        achados = []
        for (servico, esta, outra), textos in self.proprios.items():
            na_propria, na_outra = conteudo(servico, esta), conteudo(servico, outra)
            if not textos or na_propria is None or na_outra is None:
                continue
            sobra = [t for t in textos[:300] if t.encode() in na_outra]
            if sobra:
                achados.append(f"textos da {esta[:7]} achados na imagem {self.imagem(servico, outra)}: {sobra[:10]}")
            if servico == "api" and not any(t.encode() in na_propria for t in textos[:300]):
                achados.append(f"nenhum dos textos da {esta[:7]} está na própria imagem "
                               f"{self.imagem(servico, esta)}: {textos[:3]}")
        return "".join(f". {achado}" for achado in achados)

    def monta_volta(self):
        """Arvore de volta do guia: codigo da antiga e migrations da nova, byte a byte. Nenhum commit."""
        ambiente = {**os.environ, "GIT_INDEX_FILE": str(self.pasta / "tmp" / "indice")}

        def git(*partes, entrada=None):
            return self.roda(["git", "-C", self.repo, *partes], ambiente=ambiente, entrada=entrada)

        mudou = [linha.split("\t") for linha in self.git(
            "diff", "--no-renames", "--name-status", ANTIGA, NOVA, "--", "backend").splitlines()
            if "/migrations/" in linha]
        if any(tipo != "A" for tipo, _ in mudou):
            raise Parada("a nova mudou ou apagou uma migration que a antiga já tem")
        novas = {caminho for _, caminho in mudou}
        git("read-tree", ANTIGA)
        git("update-index", "--index-info", entrada="".join(
            linha + "\n" for linha in self.git("ls-tree", "-r", NOVA, "--", "backend").splitlines()
            if linha.split("\t")[1] in novas))
        volta = git("write-tree").strip()
        if volta != VOLTA:
            raise Parada(f"a árvore de volta saiu {volta}, e devia ser {VOLTA}")
        return volta

    def escolhe_versoes(self):
        self.opcoes.antiga, self.opcoes.nova, self.opcoes.ida = ANTIGA, NOVA, None
        self.opcoes.volta = self.monta_volta()
        super().escolhe_versoes()
        novas = len(self.migs[self.versoes["nova"]]) - len(self.migs[self.versoes["antiga"]])
        if novas != QUANTAS:
            raise Parada(f"a nova traz {novas} migrations, e este ensaio foi escrito para {QUANTAS}")
        self.itens = {nome: item for nome, item in self.itens.items() if not nome.startswith("[")}

    def constroi(self):
        """Rust numa fila e web na outra: uma nao depende da outra."""
        erros = []

        def fila(servicos):
            try:
                for arvore in self.arvores:
                    for servico in servicos:
                        self.monta(servico, arvore)
            except Exception as erro:
                erros.append(erro)
                PARAR.set()

        partes = [threading.Thread(target=fila, args=(s,)) for s in (("api", "mcp"), ("web",))]
        for parte in partes:
            parte.start()
        espera_partes(partes)
        if erros:
            raise erros[0]

    def monta(self, servico, arvore):
        curta, fonte = arvore[:12], self.fonte(arvore)
        self.exige_disco(10)
        comeco = agora()
        # A web da volta tem os mesmos arquivos da antiga: com a mesma cache, o Docker reusa a montagem.
        cache = self.git("rev-parse", f"{arvore}:frontend").strip()[:12] if servico == "web" else curta
        comando = ["build", *base.shlex.split(os.environ.get("CONSTRUIR_COM", "")), "--progress", "plain",
                   "--label", f"ensaio.arvore={arvore}",
                   "--build-arg", f"BUILDKIT_CACHE_MOUNT_NS=kim-ensaio-{cache}", "-t", self.imagem(servico, arvore)]
        if servico == "web":
            comando += ["--build-arg", f"NEXT_PUBLIC_API_URL={base.API_PUBLICA}",
                        "--build-arg", "NEXT_PUBLIC_MEDIA_URL=", fonte / "frontend"]
        else:
            comando += ["--target", servico, fonte / "backend"]
        self.diz(f"montando {servico} da {curta} (logs/montar-{servico}-{curta}.txt)")
        self.imagens.append(self.imagem(servico, arvore))
        self.docker(*comando, prazo=7200, registro=f"montar-{servico}-{curta}.txt")
        self.diz(f"{servico} da {curta} pronta em {(agora() - comeco) / 60:.1f} min")

    def escreve(self, fim=None):
        super().escreve(fim)
        if self.pasta is None or not self.estados:
            return
        linhas = ["", "## Rotas que deixam de responder", "",
                  "Volta = código de 0198102c com as migrations da nova. Falha = respondia antes e agora não.", "",
                  "| Momento | Rotas que falham |", "|---|---|"]
        for estado in self.estados:
            if not estado.casos:
                linhas.append("| volta | NÃO MEDIDO |")
            for caso in estado.casos:
                falhas = "; ".join(f"`GET {rota}` ({', '.join(map(str, sorted(codigos)))})"
                                   for rota, codigos in sorted(caso["falhas"].items()))
                nao_medidas = f" ({caso['limitadas']} não medidas, 429)" if caso["limitadas"] else ""
                linhas.append(f"| {caso['nome']} | {falhas or 'nenhuma'}{nao_medidas} |")
                if caso["mudou"]:
                    linhas += ["", f"Respondem na volta com conteúdo diferente do que a nova mostrava (ler): "
                               f"{', '.join(sorted(caso['mudou']))}"]
        with open(self.pasta / "relatorio.md", "a", encoding="utf-8") as saida:
            saida.write("\n".join(linhas) + "\n")


class Estado(Comum):
    """O banco e o compose do ensaio: ida, volta e ida de novo, no mesmo banco."""

    def __init__(self, montagem):
        super().__init__(montagem.opcoes)
        self.mont, self.letra = montagem, "a"
        self.id = f"{montagem.id}-a"
        self.inicio = montagem.inicio
        self.repo, self.raiz_docker = montagem.repo, montagem.raiz_docker
        self.versoes, self.migs = montagem.versoes, montagem.migs
        self.arvores, self.passos = montagem.arvores, montagem.passos
        self.portas = {s: montagem.opcoes.porta + n for n, s in enumerate(base.SERVICOS)}
        self.casos, self.fim = [], None
        self.ids, self.modelos = {}, {}

    def fonte(self, arvore):
        return self.mont.fonte(arvore)

    def imagem(self, servico, arvore):
        return self.mont.imagem(servico, arvore)

    def item(self, texto):
        return f"[{self.letra}] {texto}"

    # ---------- preparo ----------

    def prepara(self):
        for servico, porta in self.portas.items():
            with socket.socket() as teste:
                teste.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
                try:
                    teste.bind(("127.0.0.1", porta))
                except OSError:
                    raise Parada(f"a porta {porta} ({servico} do estado {self.letra}) já está em uso: use --porta")
        self.pasta = self.mont.pasta / self.letra
        for nome in ("", "tmp", "logs"):
            (self.pasta / nome).mkdir(mode=0o700)
        for passo, _, _ in self.passos:
            for conferencia in base.CONFERENCIAS:
                self.planeja(self.item(f"{passo}: {conferencia}"))
        for nome in (
                "dados criados na antiga", "ida: linhas antigas iguais (quantidade e soma)",
                "ida: índices novos valem e titles_origin_key saiu", "ida: restrições novas conferidas pelo banco",
                "volta: toda rota de leitura que abria continua abrindo",
                "volta: o mesmo pedido repetido não cria duas contas da venda",
                "ida de novo: toda rota de leitura que abria continua abrindo",
                "a antiga pura recusa o banco migrado"):
            self.planeja(self.item(nome))
        self.planeja("limpeza só do que o ensaio criou")
        self.inventa_ambiente()
        self.confere_compose()
        self.escreve()

    def inventa_ambiente(self):
        super().inventa_ambiente()
        # A rede media-link tem faixa fixa no compose; o ensaio usa a sua.
        comeco = 0
        self.faixa = f"172.31.254.{comeco}/29"
        arquivo = self.pasta / "override.yml"
        texto = arquivo.read_text().replace(f"image: {self.id}-", f"image: {self.mont.id}-")
        texto = texto.replace("  api:\n", "  api:\n    networks:\n      media-link:\n"
                              f"        ipv4_address: 172.31.254.{comeco + 2}\n", 1)
        arquivo.write_text(texto + "networks:\n  media-link:\n    ipam: !override\n      config:\n"
                           f"        - subnet: {self.faixa}\n          ip_range: 172.31.254.{comeco + 4}/30\n")

    def confere_compose(self):
        super().confere_compose()
        for arvore in self.arvores:
            pronto = json.loads(self.compose(arvore, "config", "--format", "json"))
            faixas = [f["subnet"] for f in pronto["networks"]["media-link"]["ipam"]["config"]]
            if faixas != [self.faixa]:
                raise Parada(f"a rede do estado {self.letra} saiu {faixas}: o compose precisa ser 2.24.4 ou mais novo")
            for servico in base.SERVICOS:
                if pronto["services"][servico]["image"] != self.imagem(servico, arvore):
                    raise Parada(f"o compose do estado {self.letra} usaria outra imagem de {servico}")

    # ---------- dados ----------

    def foto(self):
        foto = super().foto()
        for tabela in ("data_export.company_exports", "data_export.export_files"):
            linhas = self.sql(f"SELECT coalesce(jsonb_agg(to_jsonb(t)), '[]')::text FROM {tabela} t")
            foto[tabela] = {linha.get("id") or linha["export_id"]: linha for linha in json.loads(linhas[0][0])}
        return foto

    def cria_dados(self):
        """Alem dos dados do ensaio comum, linhas em cada tabela que as 10 migrations tocam."""
        mes = super().cria_dados()
        self.mes = mes
        self.hoje = (dt.datetime.now(dt.timezone.utc) - dt.timedelta(hours=3)).date()
        self.primeiro = dt.date.fromisoformat(mes + "-01")
        self.pessoa = self.sql("SELECT id FROM party.users")[0][0]
        hoje, depois = self.hoje.isoformat(), (self.hoje + dt.timedelta(days=60)).isoformat()
        self.alvos, self.extras = {}, []
        for n, e in enumerate(self.empresas):
            def cria(caminho, corpo):
                return self.api("POST", caminho, corpo, empresa=e)

            produtor = cria("/partners", {"name": "Produtor D", "types": ["producer"], "person_kind": "individual"})["id"]
            comprador = cria("/partners", {"name": "Comprador D", "types": ["customer"], "person_kind": "company"})["id"]
            produto, safra = self.produto2[e]
            comum = {"product_id": produto, "harvest_id": safra, "quantity": 60_000_000,
                     "delivery_from": hoje, "delivery_until": depois}
            fixo = {"pricing": "fixed", "price_per_sack": 13_000, "payment_modality": "term", "payment_term_days": 30}
            corretor = cria("/partners", {"name": "Corretor R1", "types": ["broker"], "person_kind": "individual"})["id"]
            com_corretor = {"brokerage": {"broker_id": corretor, "rate": {"kind": "per_sack", "value": 10}}}
            contratos = [cria("/contracts", {**comum, **fixo, "kind": "sale", "partner_id": comprador,
                                             **(com_corretor if k == 0 else {})})["id"] for k in range(5)]
            compra_c = cria("/contracts", {**comum, **fixo, "kind": "purchase", "partner_id": produtor})["id"]
            a_fixar = cria("/contracts", {**comum, "kind": "sale", "partner_id": comprador, "pricing": "to_be_fixed",
                                          "payment_modality": "on_fixation", "payment_term_days": 0})["id"]
            fixacao = cria("/fixations", {"contract_id": a_fixar, "quantity": 6_000_000, "price_per_sack": 13_500, "fixed_on": hoje})["id"]
            cria("/board-prices", {"product_id": produto, "price_per_sack": 12_500})
            compras = [cria("/purchases", {
                "producer_id": produtor, "product_id": produto, "harvest_id": safra, "quantity": 6_000_000,
                "purchased_on": hoje, "confirm_negative_balance": True, **preco})["id"]
                for preco in ({"spot_price": {"premium": 100}}, {"contract": {"contract_id": compra_c}})]
            for compra in compras:
                self.espera(90, "o grão da compra no estoque", lambda: self.api(
                    "GET", f"/purchases/{compra}", empresa=e)["stock_movement_id"])
            receita = cria("/categories", {"name": "Receita D", "kind": "income"})["id"]
            despesa = cria("/categories", {"name": "Despesa D", "kind": "expense"})["id"]

            def titulo(tipo, categoria, valor):
                return cria("/titles", {
                    "kind": tipo, "partner_id": comprador, "category_id": categoria, "description": f"Conta D {tipo}",
                    "installments": [{"amount": valor, "due_on": depois}]})["id"]

            aberto, perdoado = titulo("receivable", receita, 70_000), titulo("receivable", receita, 80_000)
            self.nao_cobra(e, f"/titles/{perdoado}/not-charged", {"amount": 30_000, "settled_on": hoje,
                           "reason": "Combinado de não cobrar esta parte."}, perdoado)
            tickets = [cria("/manual-tickets", {
                "direction": "inbound", "product_id": produto, "own_stock": True, "harvest_id": safra,
                "gross_weight_kg": 40_000 + 1_000 * k, "tare_weight_kg": 15_000,
                "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=5 + 7 * k)).isoformat(),
                "tractor_plate": f"DEF{k}G4{n}", "reason": "paper_ticket"})["id"] for k in range(4)]
            for ticket in tickets:
                self.espera(120, "o ticket no estoque", lambda: self.ticket_lancado(e, ticket))
            vendas, saidas = [], []
            for k, contrato in enumerate((contratos[0], contratos[1], a_fixar)):
                saida = cria("/manual-tickets", {
                    "direction": "outbound", "product_id": produto, "own_stock": True, "harvest_id": safra,
                    "partners": {"customer": comprador}, "gross_weight_kg": 25_000 + 100 * k, "tare_weight_kg": 15_000,
                    "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=2)).isoformat(),
                    "tractor_plate": f"GHI{k}J1{n}", "reason": "paper_ticket"})["id"]
                self.espera(120, "o ticket de saída no estoque", lambda: self.ticket_lancado(e, saida))
                venda = self.espera(90, "a venda do ticket", lambda: self.api(
                    "GET", f"/sales?ticket_id={saida}", empresa=e))[0]["id"]
                presa = self.api("PATCH", f"/sales/{venda}", {"contract_id": contrato}, empresa=e)
                if presa["contract_id"] != contrato:
                    raise Parada("a venda não ficou ligada ao contrato")
                vendas.append(venda)
                saidas.append(saida)
            if n == 0:
                # Lista, detalhe e relatorio das linhas criadas, abertos por nome.
                for rota, quais in (("/contracts", [*contratos, compra_c, a_fixar]), ("/sales", vendas),
                                    ("/purchases", compras), ("/fixations", [fixacao]),
                                    ("/tickets", [*tickets, *saidas]), ("/titles", [aberto]),
                                    ("/categories", [receita, despesa])):
                    self.extras += [(rota + "/{id}", f"{rota}/{i}") for i in quais]
                for contrato in (contratos[0], contratos[1], compra_c, a_fixar):
                    self.extras += [(f"{rota}?contract_id=", f"{rota}?contract_id={contrato}")
                                    for rota in ("/sales", "/purchases", "/fixations")]
                self.extras += [("/finance/reports/contracts-totals?harvest_id=",
                                 f"/finance/reports/contracts-totals?harvest_id={safra}")]
            self.alvos[e] = {"contratos": contratos, "compra_c": compra_c, "a_fixar": a_fixar, "compra": compras[0], "titulo": aberto, "receita": receita,
                             "despesa": despesa, "tickets": tickets, "saidas": saidas, "pagar": titulo("payable", despesa, 100_000),
                             "comum": comum, "comprador": comprador}
        uma = self.alvos[self.empresas[0]]
        self.criados = [(e, t) for e, a in self.alvos.items() for t in a["tickets"] + a["saidas"]]
        self.coberta = uma["saidas"][0]
        self.paga_com_a_outra()
        self.pede_exclusao()
        return mes

    def nao_cobra(self, empresa, caminho, corpo, titulo):
        """Previa e gravacao: o mesmo corpo, com a chave que a previa devolve."""
        corpo = {**corpo, "version": self.api("GET", f"/titles/{titulo}", empresa=empresa)["version"]}
        previa = self.api("POST", caminho + "/preview", corpo, empresa=empresa)
        return self.api("POST", caminho, {**corpo, "preview_token": previa["preview_token"]}, empresa=empresa)

    def paga_com_a_outra(self):
        """A primeira companhia paga com a conta da segunda: nasce o saldo entre as duas."""
        uma, outra = self.empresas
        vinculo = self.api("POST", "/sharing-links", {"company_id": outra}, empresa=uma)["id"]
        conta = self.api("POST", "/accounts", {"name": "Banco D", "kind": "bank", "opening_balance": 5_000_000,
                                               "opening_on": self.hoje.isoformat(),
                                               "bank": {"bank_code": "001", "branch": "1234-5", "number": "98765-0"}},
                         empresa=outra)["id"]
        self.api("POST", f"/sharing-links/{vinculo}/offers", {"account_id": conta}, empresa=outra)
        pago = self.api("POST", "/intercompany-payments", {
            "title_id": self.alvos[uma]["pagar"], "installment_number": 1, "account_id": conta, "amount": 100_000,
            "settled_on": self.hoje.isoformat()}, empresa=uma)
        self.pagamento, self.deve = pago["id"], pago["expense"]["payable_title_id"]

    def pede_exclusao(self):
        """Por SQL: pela API o pedido exige o codigo mandado por e-mail e apagaria a companhia de verdade."""
        terceira = self.api("POST", "/companies", {"name": "Cerealista Ensaio Três", "kind": "grain_merchant",
                                                   "document": "11.555.666/0001-22"})["id"]
        self.pedido, self.arquivo = str(uuid.uuid4()), str(uuid.uuid4())
        self.sql(f"""
            BEGIN;
            INSERT INTO party.company_purge_requests
              (id, company_id, requested_by, channel, status, purge_at, canceled_by, created_at)
            VALUES ('{self.pedido}', '{self.empresas[0]}', '{self.pessoa}', 'email', 'canceled', NULL,
                    '{self.pessoa}', now() - interval '40 days'),
                   ('{uuid.uuid4()}', '{terceira}', '{self.pessoa}', 'email', 'scheduled',
                    now() + interval '300 days', NULL, now());
            INSERT INTO data_export.company_exports
              (id, company_id, purge_request_id, company_name, requested_by, owner_ids, status, ready_at,
               expires_at, created_at)
            VALUES ('{self.arquivo}', '{self.empresas[0]}', '{self.pedido}', 'Cerealista Ensaio Um',
                    '{self.pessoa}', ARRAY['{self.pessoa}']::uuid[], 'expired', now() - interval '39 days',
                    now() - interval '9 days', now() - interval '40 days');
            COMMIT;""")

    # ---------- ida ----------

    def sem_conferir(self):
        return {tuple(linha) for linha in self.sql(
            "SELECT conrelid::regclass, conname FROM pg_constraint WHERE NOT convalidated")}

    def confere_migracao(self, sem_conferir_antes):
        depois, erros, somas, cheias = self.foto(), [], [], []
        for tabela in TOCADAS:
            velhas = self.dados_antes[tabela]
            # So as linhas que ja existiam: uma linha criada depois da troca nao e mudanca nelas.
            novas = {chave: linha for chave, linha in depois[tabela].items() if chave in velhas}
            colunas = sorted(next(iter(velhas.values())))

            def soma(linhas):
                return hashlib.sha256(json.dumps(
                    [[linhas[chave].get(c) for c in colunas] for chave in sorted(linhas)],
                    ensure_ascii=False).encode()).hexdigest()[:16]

            antes, agora_ = (len(velhas), soma(velhas)), (len(novas), soma(novas))
            criadas_depois = len(depois[tabela]) - len(novas)
            somas.append(f"{tabela} {antes[0]} linhas {antes[1]}"
                         + (f" (mais {criadas_depois} criada(s) depois da troca)" if criadas_depois else ""))
            if antes != agora_:
                erros.append(f"{tabela}: {antes} antes, {agora_} depois")
            criadas = set(next(iter(novas.values()), {})) - set(colunas)
            cheias += [f"{tabela}.{c}" for c in sorted(criadas)
                       if any(l[c] not in (None, [], PADROES.get((tabela, c))) for l in novas.values())]
        if cheias:
            erros.append("coluna nova já veio preenchida: " + ", ".join(cheias))
        self.marca(self.item("ida: linhas antigas iguais (quantidade e soma)"), not erros,
                   "; ".join(erros or somas))
        achados = dict(self.sql(
            "SELECT c.relname, i.indisvalid AND i.indisready AND i.indisunique FROM pg_index i "
            "JOIN pg_class c ON c.oid = i.indexrelid JOIN pg_namespace n ON n.oid = c.relnamespace "
            f"WHERE n.nspname = 'finance' AND c.relname IN ({', '.join(repr(i) for i in (*INDICES, RETIRADO))})"))
        invalidos = self.sql("SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid")
        # A prova direta: uma segunda conta viva da mesma venda, por SQL, tem de bater no indice (nada fica gravado).
        try:
            self.sql("BEGIN; INSERT INTO finance.titles SELECT (jsonb_populate_record(t, "
                     "jsonb_build_object('id', gen_random_uuid(), 'origin_seq', 2))).* FROM finance.titles t "
                     "WHERE t.origin = 'sale' AND t.deleted_at IS NULL LIMIT 1; ROLLBACK;")
            copia = "o banco ACEITOU uma segunda conta da mesma venda"
        except Parada as erro:
            copia = "" if "titles_origin_active_key" in str(erro) else f"a cópia falhou por outro motivo: {str(erro)[-300:]}"
        self.marca(self.item("ida: índices novos valem e titles_origin_key saiu"),
                   achados == {indice: "t" for indice in INDICES} and not invalidos and not copia,
                   f"índices {achados}; inválidos no banco: {len(invalidos)}; "
                   + (copia or "segunda conta da mesma venda recusada pelo banco"))
        novas = self.sem_conferir() - sem_conferir_antes
        self.marca(self.item("ida: restrições novas conferidas pelo banco"), not novas,
                   ", ".join(nome for _, nome in sorted(novas)) or "nenhuma ficou NOT VALID")

    # ---------- o que a nova grava pela API, antes da volta ----------

    def grava_na_nova(self):
        """Fecha a compra por contrato cobrando a diferenca e marca um ticket «Não lançar»."""
        e = self.empresas[0]
        contrato = self.alvos[e]["compra_c"]
        fechado = self.api("POST", f"/contracts/{contrato}/close", {"charge": {
            "amount": 90_000, "due_on": (self.hoje + dt.timedelta(days=30)).isoformat()}}, empresa=e)
        titulo = fechado["shortfall"]["title_id"]
        balanca = self.api("POST", "/scales", {"name": "Balança R1", "responsible_user_id": self.pessoa},
                           empresa=e)["id"]
        ticket, produto_la, produtor_la = (str(uuid.uuid4()) for _ in range(3))
        # So o ticket da balanca nasce por SQL (pela API viria do programa da balanca); a marca vai pela API.
        self.sql(f"""
            BEGIN;
            INSERT INTO weighing.tickets
              (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg, gross_weight_kg,
               first_weighing_at, second_weighing_at, sent_fingerprint, created_at)
            SELECT '{ticket}', company_id, '{balanca}', 'r1-1', '9001', 'outbound', tare_weight_kg, gross_weight_kg,
                   second_weighing_at, second_weighing_at, 'r1', now()
              FROM weighing.tickets WHERE id = '{self.coberta}';
            INSERT INTO weighing.ticket_stock (ticket_id, stock_status) VALUES ('{ticket}', 'awaiting_links');
            INSERT INTO weighing.product_aliases
              (id, company_id, scale_id, external_id, name, normalized_name, product_id, created_at)
            VALUES ('{produto_la}', '{e}', '{balanca}', 'r1', 'Grão R1', 'grao r1', '{self.produto2[e][0]}', now());
            INSERT INTO weighing.ticket_products (ticket_id, name, alias_id)
            VALUES ('{ticket}', 'Grão R1', '{produto_la}');
            INSERT INTO weighing.participant_aliases
              (id, company_id, scale_id, partner_type, external_id, name, normalized_name, own_stock, created_at)
            VALUES ('{produtor_la}', '{e}', '{balanca}', 'producer', 'r1', 'Estoque próprio', 'estoque proprio', true,
                    now());
            INSERT INTO weighing.ticket_participants (ticket_id, partner_type, name, alias_id)
            VALUES ('{ticket}', 'producer', 'Estoque próprio', '{produtor_la}');
            COMMIT;""")
        saidas = [o for o in self.api("GET", f"/tickets/{ticket}/covering-exits", empresa=e)
                  if o["covered_by_id"] == self.coberta]
        if not saidas:
            raise Parada("a saída manual não apareceu para cobrir o ticket da balança")
        marca = {"covered_by": saidas[0]["covered_by"], "covered_by_id": self.coberta,
                 "reason": "Carga já lançada à mão."}
        if float(saidas[0]["difference_kg"]):
            marca["confirmed_difference_kg"] = saidas[0]["difference_kg"]
        self.api("POST", f"/tickets/{ticket}/do-not-post", marca, empresa=e)
        self.criados.append((e, ticket))
        self.extras += [("/contracts/{id}", f"/contracts/{contrato}"), ("/titles/{id}", f"/titles/{titulo}"),
                        ("/tickets/{id}", f"/tickets/{ticket}")]

    # ---------- estados ----------

    def pede(self, empresa, metodo, caminho, corpo=None):
        """(codigo, corpo), sem parar em erro: aqui o codigo e o resultado."""
        cabecalhos = {"Origin": base.SITE, "X-Forwarded-For": "203.0.113.7", "Cookie": self.sessao,
                      "X-Company-Id": empresa, "Content-Type": "application/json"}
        try:
            codigo, _, texto = self.http("api", metodo, caminho,
                                         None if corpo is None else json.dumps(corpo).encode(), cabecalhos)
        except (OSError, http.client.HTTPException):
            return 0, None
        try:
            return codigo, json.loads(texto)
        except ValueError:
            return codigo, None

    # ---------- rotas da antiga ----------

    def le_rotas(self):
        spec = json.loads(self.git("show", f"{ANTIGA}:backend/openapi.json"))
        self.rotas = []
        for caminho, metodos in spec["paths"].items():
            if "get" in metodos and not caminho.startswith(FORA):
                consulta = [p for p in metodos["get"].get("parameters", []) if p.get("in") == "query"]
                self.rotas.append((caminho, [p["name"] for p in consulta if p.get("required")],
                                   any(p["name"] == "per_page" for p in consulta)))
        # As listas primeiro: delas saem os ids das outras.
        primeiras = ("/harvests", "/partners", "/products", "/employees")
        self.rotas.sort(key=lambda r: ("{" in r[0], r[0] not in primeiras, r[0]))

    def enderecos(self, n, caminho, pedidos, pagina):
        """Os enderecos a abrir para uma rota; nenhum quando faltam dados para ela."""
        mes, hoje = self.primeiro.strftime("%Y-%m"), self.hoje.isoformat()
        listas = {"harvest_id": "/harvests", "product_id": "/products", "seller_id": "/partners",
                  "partner_id": "/partners", "producer_id": "/partners", "employee_id": "/employees"}
        fixos = {"from": self.primeiro.isoformat(), "to": hoje, "from_month": mes, "to_month": hoje[:7],
                 "competence": hoje[:8] + "01", "year": self.hoje.year, "run_type": "monthly", "kind": "sale",
                 "amount": 120_000, "settled_on": hoje, "month": mes, "date": hoje, "number": 1}
        consultas = [{"per_page": 100} if pagina else {}]
        for nome in pedidos:
            opcoes = [fixos[nome]] if nome in fixos else self.ids.get((n, listas.get(nome)), [])
            consultas = [{**c, nome: opcao} for c in consultas for opcao in opcoes]
        prontos = [""]
        for pedaco in re.split(r"(\{\w+\})", caminho):
            if not pedaco.startswith("{"):
                prontos = [p + pedaco for p in prontos]
                continue
            nome = pedaco[1:-1]
            if nome == "id":
                opcoes = self.ids.get((n, caminho.split("/{", 1)[0]), [])
            else:
                opcoes = [fixos[nome]] if nome in fixos else self.ids.get((n, listas.get(nome)), [])
            prontos = [p + str(opcao) for p in prontos for opcao in opcoes]
        return [p + ("?" + urllib.parse.urlencode(c) if c else "") for p in prontos for c in consultas]

    def abre_tudo(self):
        """Abre toda rota de leitura da antiga, nas duas companhias, com os ids que as listas mostram."""
        vieram = {}
        for modelo, endereco in self.extras:
            vieram[0, endereco] = self.pede(self.empresas[0], "GET", endereco)
            self.modelos[endereco] = modelo
        for n, e in enumerate(self.empresas):
            for caminho, pedidos, pagina in self.rotas:
                for endereco in self.enderecos(n, caminho, pedidos, pagina):
                    if PARAR.is_set() or agora() > self.inicio + self.opcoes.limite_min * 60:
                        raise Parada("parado no meio das rotas: interrompido ou passou do limite total")
                    codigo, corpo = self.pede(e, "GET", endereco)
                    vieram[n, endereco] = (codigo, corpo)
                    self.modelos[endereco] = caminho
                    dados = corpo.get("data") if codigo == 200 and isinstance(corpo, dict) else None
                    if isinstance(dados, list) and "{" not in caminho:
                        # Guarda os ids: quando a lista falhar, os detalhes ainda sao abertos.
                        guardados = self.ids.setdefault((n, caminho), [])
                        guardados += [d["id"] for d in dados[:30] if isinstance(d, dict) and isinstance(
                            d.get("id"), str) and d["id"] not in guardados]
        return vieram

    def compara(self, nome, quem, na_nova=None, instaveis=()):
        """Falha = nao responde 2xx agora, e respondia (ou o erro e do servidor)."""
        falhas, mudou, limitadas = {}, set(), 0
        for (n, endereco), (codigo, corpo) in self.abre_tudo().items():
            # Endereco que nao existia antes: espera-se dele o que a mesma rota ja respondia.
            antes = self.na_antiga.get((n, endereco), (200 if self.modelos[endereco] in self.abertas else 404,))[0]
            if codigo == 429:
                limitadas += 1
            elif not 200 <= codigo < 300:
                if 200 <= antes < 300 or (not 200 <= codigo < 500 and codigo != antes):
                    falhas.setdefault(self.modelos[endereco], set()).add(codigo or "sem resposta")
            elif na_nova and (n, endereco) not in instaveis:
                la_codigo, la = na_nova.get((n, endereco), (None, None))
                if la_codigo == 200 and self.diferencas(corpo, la):
                    mudou.add(self.modelos[endereco])
        self.casos.append({"nome": nome, "quem": quem, "falhas": falhas, "mudou": mudou, "limitadas": limitadas})
        self.nota(f"{nome}: {len(falhas)} rota(s) da antiga falham" + (
            f": {', '.join(sorted(falhas))}" if falhas else "") + (
            f"; {limitadas} endereço(s) não medidos (429)" if limitadas else ""))

    # ---------- provas de cada estado ----------

    @classmethod
    def campos_da_antiga(cls, nova, antiga):
        if isinstance(nova, dict) and isinstance(antiga, dict):
            return {c: cls.campos_da_antiga(v, antiga[c]) for c, v in nova.items() if c in antiga}
        if isinstance(nova, list) and isinstance(antiga, list) and antiga:
            return [cls.campos_da_antiga(v, antiga[min(i, len(antiga) - 1)]) for i, v in enumerate(nova)]
        return nova

    def prova_recusa(self):
        """A antiga pura, com o banco ja migrado: sobe como num Deploy e tem de dar o erro que o guia descreve."""
        antiga, antes = self.versoes["antiga"], self.aplicadas()
        self.compose(antiga, "up", "-d", "--no-build", "--no-deps", "api", prazo=240, registro="antiga-pura-up.txt")
        conteiner = self.conteiner("api")

        def log():
            _, saida, erro = self.docker("logs", conteiner, aceita_erro=True, registro="antiga-pura.txt")
            return RECUSA in saida + erro

        limite, recusou = agora() + 120, log()
        while not recusou and agora() < limite:
            time.sleep(3)
            recusou = log()
        saude = self.docker("inspect", "-f", "{{.State.Health.Status}}", conteiner).strip()
        self.compose(antiga, "stop", "api", prazo=120)
        self.marca(self.item("a antiga pura recusa o banco migrado"),
                   recusou and saude != "healthy" and self.aplicadas() == antes,
                   f"{'com' if recusou else 'SEM'} a frase \"{RECUSA}\" no log (logs/antiga-pura.txt); saúde {saude}; "
                   "migrations do banco conferidas antes e depois")

    # ---------- o mesmo pedido duas vezes ----------

    def duas_vezes(self):
        """Na volta, sem o indice titles_origin_key: o mesmo PATCH, ao mesmo tempo e outra vez depois."""
        e = self.empresas[0]
        a, (produto, safra) = self.alvos[e], self.produto2[e]
        contrato = self.api("POST", "/contracts", {
            **a["comum"], "kind": "sale", "partner_id": a["comprador"], "pricing": "fixed", "price_per_sack": 13_000,
            "payment_modality": "term", "payment_term_days": 30}, empresa=e)["id"]
        casos = {"preço digitado": {"price_per_sack": 13_000},
                 "ligada a contrato de preço fixo": {"contract_id": contrato}}
        erros, vieram = [], []
        for k, (nome, corpo) in enumerate(casos.items()):
            saida = self.api("POST", "/manual-tickets", {
                "direction": "outbound", "product_id": produto, "own_stock": True, "harvest_id": safra,
                "partners": {"customer": a["comprador"]}, "gross_weight_kg": 25_000 + 100 * k,
                "tare_weight_kg": 15_000, "tractor_plate": f"KLM{k}N12", "reason": "paper_ticket",
                "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=2)).isoformat()},
                empresa=e)["id"]
            self.espera(120, "o ticket de saída no estoque", lambda: self.ticket_lancado(e, saida))
            venda = self.espera(90, "a venda do ticket", lambda: self.api(
                "GET", f"/sales?ticket_id={saida}", empresa=e))[0]["id"]
            largada, codigos = threading.Barrier(8), []

            def pede():
                largada.wait(timeout=30)
                codigos.append(self.pede(e, "PATCH", f"/sales/{venda}", corpo)[0])

            # A linha da venda fica presa para os oito lerem a venda pendente antes de qualquer um gravar.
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
            contas = int(self.sql("SELECT count(*) FROM finance.titles WHERE origin = 'sale' "
                                  f"AND origin_id = '{venda}' AND deleted_at IS NULL")[0][0])
            vieram.append(f"{nome}: respostas {sorted(codigos)}, contas da venda {contas}")
            if contas != 1:
                erros.append(f"{nome}: {contas} contas")
            if len(codigos) != 9 or juntos != [200] + [409] * 7 or not 400 <= codigos[-1] < 500 or codigos[-1] == 429:
                erros.append(f"{nome}: resposta fora do esperado")
        self.marca(self.item("volta: o mesmo pedido repetido não cria duas contas da venda"), not erros,
                   "; ".join(erros + vieram))

    # ---------- o ensaio inteiro ----------

    def relatorio_r2(self, quando):
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "r2-dry-run.sql")) as arquivo:
            consulta = arquivo.read()
        antes = self.foto_quieta()
        saida = self.docker("exec", "-i", f"{self.id}-postgres", "psql", "-X", "-v", "ON_ERROR_STOP=1",
                            "-U", "scvc", "-d", "scvc", entrada=consulta, prazo=300)
        print(f"=== r2-dry-run {quando}\n{self.esconde(saida)}\n=== fim r2-dry-run {quando}", flush=True)
        if antes != self.foto_quieta() or "DR-10" not in saida:
            raise Parada(f"relatório r2, {quando}: mudou dados ou não chegou ao fim")
        self.nota(f"relatório r2, {quando}: rodou até o fim e não mudou nada, {len(saida.splitlines())} linhas")

    def ciclo(self):
        (ida, antiga, nova), (volta, _, de_volta), (de_novo_, _, outra_vez) = self.passos
        self.le_rotas()
        self.abre_eventos()
        self.prepara_banco(antiga)
        self.sobe(antiga, "a-antiga")
        self.entra()
        self.cria_dados()
        self.liga_assistente()
        self.na_antiga = self.abre_tudo()
        self.abertas = {self.modelos[u] for (_, u), (codigo, _) in self.na_antiga.items() if 200 <= codigo < 300}
        fechadas = sorted({r[0] for r in self.rotas} - self.abertas)
        self.nota(f"rotas de leitura da antiga: {len(self.abertas)} abertas com dados; {len(fechadas)} sem dado "
                  f"para abrir, não provadas: {', '.join(fechadas)}")
        faltam = sorted(LEITURAS - self.abertas)
        faltam += [u for _, u in self.extras if self.na_antiga[0, u][0] != 200]
        if faltam:
            raise Parada(f"a antiga não abriu, antes de tudo: {', '.join(faltam)}")
        self.dados_antes = self.foto_quieta()
        vazias = [t for t in (*base.COM_DADOS, *TOCADAS) if not self.dados_antes.get(t)]
        if vazias:
            raise Parada(f"sem nenhuma linha na antiga: {', '.join(vazias)}")
        self.respostas_antes = da_antiga = self.respostas()
        self.marca(self.item("dados criados na antiga"), True, ", ".join(
            f"{t} {len(self.dados_antes[t])}" for t in TOCADAS))
        self.relatorio_r2("antes")
        sem_conferir = self.sem_conferir()
        self.sonda = base.Sonda(self.portas)
        try:
            time.sleep(6)
            self.troca("a", ida, antiga, nova)
            self.confere_migracao(sem_conferir)
            self.relatorio_r2("depois")

            self.grava_na_nova()
            na_nova = self.abre_tudo()
            repetida = self.abre_tudo()
            instaveis = {chave for chave, valor in repetida.items() if na_nova.get(chave) != valor}
            # A volta e a antiga: responde tudo o que ela respondia, e nao os campos que so a nova tem.
            self.dados_antes, na_nova_agora = self.foto_quieta(), self.respostas()
            self.respostas_antes = {k: self.campos_da_antiga(r, da_antiga[k]) for k, r in na_nova_agora.items()}
            self.troca("a", volta, nova, de_volta)
            self.compara("volta", "", na_nova, instaveis)
            caso = self.casos[0]
            outras = sorted(caso["mudou"] - PODEM_MUDAR)
            self.marca(self.item("volta: toda rota de leitura que abria continua abrindo"),
                       not caso["falhas"] and not caso["limitadas"] and not outras,
                       f"falham: {', '.join(sorted(caso['falhas'])) or 'nenhuma'}; não medidas: {caso['limitadas']}; "
                       f"conteúdo diferente sem explicação: {', '.join(outras) or 'nenhuma'}")
            self.duas_vezes()

            self.liga_assistente()
            self.dados_antes, self.respostas_antes = self.foto_quieta(), self.respostas()
            self.troca("a", de_novo_, de_volta, outra_vez)
            # So os enderecos que a antiga abriu: os criados na volta nao tem medida de antes.
            depois = self.abre_tudo()
            falham = sorted({self.modelos[u] + f" ({codigo})" for (n, u), (codigo, _) in depois.items()
                             if 200 <= self.na_antiga.get((n, u), (0,))[0] < 300 and not 200 <= codigo < 300})
            for e, ticket in self.criados:
                codigo = self.pede(e, "GET", f"/tickets/{ticket}/covering-exits")[0]
                if not 200 <= codigo < 500:
                    falham.append(f"/tickets/{ticket}/covering-exits ({codigo})")
            self.marca(self.item("ida de novo: toda rota de leitura que abria continua abrindo"), not falham,
                       ", ".join(falham) or "nenhuma falha")
        finally:
            self.sonda.para()
        self.prova_recusa()
        self.derruba()

    def assistente_errado(self, estado, acabou_de_desligar=False):
        # A troca passa a letra do estado; aqui o assistente fica sempre ligado.
        return super().assistente_errado("ligado", acabou_de_desligar)

    def trabalha(self):
        try:
            self.ciclo()
        except Parada as erro:
            self.fim = f"PAROU: {erro}"
        except Exception as erro:
            self.fim = f"PAROU por um defeito do próprio script: {type(erro).__name__}: {erro}"
        self.encerra()

    def encerra(self):
        if self.limpo or self.pasta is None:
            return
        try:
            self.limpa()
        except Exception as erro:
            self.fim = self.fim or f"PAROU na limpeza: {erro}"
        self.fim = self.esconde(self.fim or ("TUDO SIM" if self.tudo_certo() else "HÁ ITENS COM NÃO"))
        self.escreve(self.fim)
        self.diz(self.fim)


def espera_partes(partes):
    """Espera em fatias, para um sinal ser atendido; interrompido, manda parar e espera o comando em curso."""
    try:
        while any(parte.is_alive() for parte in partes):
            for parte in partes:
                parte.join(timeout=0.5)
    except BaseException:
        PARAR.set()
        for parte in partes:
            parte.join()
        raise


def principal():
    leitor = argparse.ArgumentParser(description="Ensaio 0198102c -> ba787c33, ida, volta e ida de novo (só na nuvem)")
    leitor.add_argument("--pasta", required=True, help="pasta de trabalho, que ainda não existe")
    leitor.add_argument("--limite-min", type=int, default=180, help="teto do ensaio inteiro, em minutos")
    leitor.add_argument("--porta", type=int, default=18080, help="primeira porta; o ensaio usa três")
    mont = Montagem(leitor.parse_args())

    def encerra_tudo():
        for estado in mont.estados:
            estado.encerra()
        mont.limpa()

    def interrompe(numero, _):
        raise Parada(f"interrompido pelo sinal {numero}")

    sinais = (signal.SIGTERM, signal.SIGHUP, signal.SIGINT)
    for sinal in sinais:
        signal.signal(sinal, interrompe)
    atexit.register(encerra_tudo)

    fim = None
    try:
        mont.prepara()
        mont.escolhe_versoes()
        mont.extrai()
        mont.confere_fontes()
        mont.estados.append(Estado(mont))
        mont.estados[0].prepara()
        mont.constroi()
        mont.confere_imagens()
        mont.estados[0].trabalha()
    except Parada as erro:
        fim = f"PAROU: {erro}"
    except Exception as erro:
        fim = f"PAROU por um defeito do próprio script: {type(erro).__name__}: {erro}"
    for sinal in sinais:
        signal.signal(sinal, signal.SIG_IGN)
    try:
        encerra_tudo()
    except Exception as erro:
        fim = fim or f"PAROU na limpeza: {erro}"
    certo = fim is None and mont.tudo_certo() and bool(mont.estados) and all(
        estado.fim == "TUDO SIM" for estado in mont.estados)
    fim = fim or ("TUDO SIM: tudo medido e conferido" if certo
                  else "HÁ ITENS COM NÃO")
    mont.escreve(fim)
    mont.diz(fim)
    if mont.pasta:
        mont.diz(f"relatório: {mont.pasta / 'relatorio.md'}")
    return 0 if certo else 1


if __name__ == "__main__":
    sys.exit(principal())
