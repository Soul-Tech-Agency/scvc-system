import Link from "next/link";

import { MAIN_CONTENT_ID, SkipLink } from "@/components/shared/skip-link";
import { Button } from "@/components/ui/button";

import {
  DOCUMENT_FONT_LICENSES,
  GPL_FILE,
  HEIC_CONVERTER_FILE,
  HEIC_CONVERTER_SOURCE_PATH,
  HEIC_COMPONENTS,
  HEIC_NOTICE_FILE,
  LGPL_FILE,
  LICENSES_PAGE_TITLE,
} from "../lib/third-party-licenses";

const EXTERNAL_LINK_CLASS = "font-medium text-primary underline underline-offset-4 wrap-anywhere";

function LicenseText({ title, file, text }: { title: string; file: string; text: string }) {
  return (
    <details className="rounded-md border bg-card">
      <summary className="cursor-pointer px-4 py-3 text-sm font-medium max-md:min-h-11">{title}</summary>
      <div className="flex flex-col gap-3 border-t px-4 py-3">
        <a href={file} className={EXTERNAL_LINK_CLASS}>
          Abrir o texto em arquivo
        </a>
        <pre className="font-mono text-xs leading-relaxed whitespace-pre-wrap wrap-anywhere">{text}</pre>
      </div>
    </details>
  );
}

export function ThirdPartyLicensesPage({ lgplText, gplText }: { lgplText: string; gplText: string }) {
  return (
    <>
      <SkipLink />
      <main id={MAIN_CONTENT_ID} className="mx-auto flex w-full max-w-3xl flex-col gap-8 px-4 py-8 sm:py-12">
        <div className="flex flex-col gap-2">
          <h1 className="text-xl font-semibold tracking-tight sm:text-2xl">{LICENSES_PAGE_TITLE}</h1>
          <p className="text-sm text-muted-foreground">
            O sistema usa software livre de terceiros. Esta página traz a licença de cada um e onde obter o código-fonte.
          </p>
        </div>

        <section aria-labelledby="heic-converter" className="flex flex-col gap-4">
          <h2 id="heic-converter" className="text-lg font-semibold">
            Conversor de fotos HEIC
          </h2>
          <p className="text-sm">
            Quando você anexa uma foto HEIC (o formato das fotos do iPhone), o navegador a converte em JPEG antes de
            enviar. A conversão usa as bibliotecas abaixo, todas sob a GNU Lesser General Public License, versão 3 ou
            (a seu critério) qualquer versão posterior (LGPL-3.0-or-later).
          </p>
          <ul className="flex flex-col gap-3">
            {HEIC_COMPONENTS.map((component) => (
              <li key={component.name} className="flex flex-col gap-1 rounded-md border bg-card p-4 text-sm">
                <h3 className="font-medium">{`${component.name} ${component.version}`}</h3>
                <p className="text-muted-foreground">{component.role}</p>
                <p>{`Licença: ${component.license}`}</p>
                {component.credits.map((credit) => (
                  <p key={credit}>{credit}</p>
                ))}
                <p>
                  {"Código-fonte: "}
                  <a href={component.source} className={EXTERNAL_LINK_CLASS} rel="noopener noreferrer">
                    {component.source}
                  </a>
                </p>
              </li>
            ))}
          </ul>
          <div className="flex flex-col gap-2 text-sm">
            <h3 className="font-medium">Código-fonte e substituição</h3>
            <p>
              O código-fonte correspondente dessas bibliotecas está nos endereços acima e também pode ser pedido por
              escrito a quem opera este serviço.
            </p>
            <p>
              O conversor não faz parte do pacote principal do sistema. Ele é servido sem modificações como um arquivo
              separado, sempre no mesmo endereço,{" "}
              <a href={HEIC_CONVERTER_FILE} className={EXTERNAL_LINK_CLASS}>
                {HEIC_CONVERTER_FILE}
              </a>
              , e o navegador só o carrega quando uma foto HEIC é anexada. O sistema usa apenas a função{" "}
              <code className="font-mono">heicTo</code> desse arquivo.
            </p>
            <p>
              Para usar uma versão modificada da biblioteca, basta trocar esse arquivo por outro módulo JavaScript que
              exporte a mesma função <code className="font-mono">heicTo</code>. Quem opera o serviço faz isso
              substituindo <code className="font-mono wrap-anywhere">{HEIC_CONVERTER_SOURCE_PATH}</code> no código do
              sistema ou o arquivo publicado no servidor; quem usa o sistema pode fazer a troca no próprio navegador,
              com a substituição local de arquivos das ferramentas de desenvolvedor.
            </p>
            <p>
              Essas bibliotecas são distribuídas sem nenhuma garantia, nem mesmo a garantia implícita de
              comerciabilidade ou de adequação a um fim específico. Veja os detalhes nas licenças abaixo.
            </p>
            <p>
              <a href={HEIC_NOTICE_FILE} className={EXTERNAL_LINK_CLASS}>
                Aviso completo em inglês, com as licenças (arquivo de texto)
              </a>
            </p>
          </div>
        </section>

        <section aria-labelledby="document-fonts" className="flex flex-col gap-4">
          <h2 id="document-fonts" className="text-lg font-semibold">
            Fontes dos documentos
          </h2>
          <ul className="flex flex-col gap-3">
            {DOCUMENT_FONT_LICENSES.map((font) => (
              <li key={font.name} className="flex flex-col gap-1 rounded-md border bg-card p-4 text-sm">
                <h3 className="font-medium">{font.name}</h3>
                <p className="text-muted-foreground">{font.role}</p>
                <p>{`Licença: ${font.license}`}</p>
                <p>
                  <a href={font.file} className={EXTERNAL_LINK_CLASS}>
                    {`Licença de ${font.name} em inglês (arquivo de texto)`}
                  </a>
                </p>
                <p>
                  {"Origem: "}
                  <a href={font.source} className={EXTERNAL_LINK_CLASS} rel="noopener noreferrer">
                    {font.source}
                  </a>
                </p>
              </li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="license-texts" className="flex flex-col gap-3">
          <h2 id="license-texts" className="text-lg font-semibold">
            Textos das licenças
          </h2>
          <p className="text-sm text-muted-foreground">
            A LGPL versão 3 incorpora os termos da GPL versão 3, por isso as duas vêm aqui, no original em inglês.
          </p>
          <LicenseText title="GNU Lesser General Public License, versão 3" file={LGPL_FILE} text={lgplText} />
          <LicenseText title="GNU General Public License, versão 3" file={GPL_FILE} text={gplText} />
        </section>

        <div>
          <Button asChild variant="outline">
            <Link href="/">Ir para o início</Link>
          </Button>
        </div>
      </main>
    </>
  );
}
