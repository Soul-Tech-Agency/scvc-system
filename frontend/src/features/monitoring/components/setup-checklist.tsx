export const CHECKLIST_TEXTS = {
  heading: "Como configurar a câmera no local",
  step1:
    "Ligue a câmera perto do roteador Starlink e conecte-a ao Wi-Fi (app Intelbras SIM Next, ou IP Utility e o painel web da câmera). Crie uma senha forte de administrador e atualize o firmware.",
  step2: "Vídeo:",
  step2Main: "fluxo principal em 1080p, gravando no cartão micro SD (use um cartão de alta resistência, “High Endurance”);",
  step2Extra: "fluxo extra em H.264, até 720p, a 512 kbps;",
  step2Mic: "microfone desligado.",
  step3Dialog: { before: "Rede → RTMP: ative, escolha o ", strong: "fluxo extra", after: " e cole a URL acima." },
  step3Config: {
    before: "Rede → RTMP: ative, escolha o ",
    strong: "fluxo extra",
    after: " e cole a URL que o sistema mostrou ao cadastrar a câmera. Se você não tem mais a URL, gere uma nova chave.",
  },
  step4:
    "Instale a câmera no lugar definitivo; proteja os conectores do cabo (caixa de passagem ou fita autofusão); confira o sinal do Wi-Fi no ponto final.",
  step5: { before: "Confira no sistema que a câmera aparece ", strong: "Online", after: "." },
  lgpdHeading: "Avisos sobre a filmagem (LGPD)",
  lgpdSign: "Coloque uma placa visível na área filmada: Ambiente monitorado por câmeras.",
  lgpdNotice: "Entregue aos funcionários um aviso por escrito sobre as câmeras.",
};

export function SetupSteps({ variant }: { variant: "dialog" | "config" }) {
  const step3 = variant === "dialog" ? CHECKLIST_TEXTS.step3Dialog : CHECKLIST_TEXTS.step3Config;
  return (
    <ol className="flex list-decimal flex-col gap-2 pl-5 text-base sm:text-sm">
      <li>{CHECKLIST_TEXTS.step1}</li>
      <li>
        {CHECKLIST_TEXTS.step2}
        <ul className="mt-1 flex list-disc flex-col gap-1 pl-5">
          <li>{CHECKLIST_TEXTS.step2Main}</li>
          <li>{CHECKLIST_TEXTS.step2Extra}</li>
          <li>{CHECKLIST_TEXTS.step2Mic}</li>
        </ul>
      </li>
      <li>
        {step3.before}
        <strong>{step3.strong}</strong>
        {step3.after}
      </li>
      <li>{CHECKLIST_TEXTS.step4}</li>
      <li>
        {CHECKLIST_TEXTS.step5.before}
        <strong>{CHECKLIST_TEXTS.step5.strong}</strong>
        {CHECKLIST_TEXTS.step5.after}
      </li>
    </ol>
  );
}

export function LgpdReminders({ headingLevel }: { headingLevel: "h3" | "h4" }) {
  const Heading = headingLevel;
  return (
    <section className="flex flex-col gap-2">
      <Heading className="text-sm font-semibold">{CHECKLIST_TEXTS.lgpdHeading}</Heading>
      <ul className="flex list-disc flex-col gap-1 pl-5 text-base sm:text-sm">
        <li>{CHECKLIST_TEXTS.lgpdSign}</li>
        <li>{CHECKLIST_TEXTS.lgpdNotice}</li>
      </ul>
    </section>
  );
}
