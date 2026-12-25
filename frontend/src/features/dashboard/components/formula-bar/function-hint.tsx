import { Fragment } from "react";

import { argumentNames, type Call } from "../../lib/formula-text/functions";

export function FunctionHint({ call: { info, argument } }: { call: Call }) {
  const names = argumentNames(info);
  const current = Math.min(argument, names.length - 1);
  return (
    <div className="mt-2 flex flex-col text-sm">
      <p className="wrap-anywhere">
        {info.name}(
        {names.map((name, index) => (
          <Fragment key={name}>
            {index > 0 ? ";" : null}
            {index === current ? <strong className="font-semibold underline">{name}</strong> : name}
          </Fragment>
        ))}
        )
      </p>
      <p className="text-muted-foreground">{info.help}</p>
    </div>
  );
}
